use std::io::BufRead;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::error::AppError;

#[derive(Clone, serde::Serialize)]
struct LinePayload {
    line: String,
}

#[derive(Clone, serde::Serialize)]
struct ProgressPayload {
    percent: f64,
    eta: String,
}

/// Spawn a subprocess and stream its output line-by-line to the frontend.
/// Returns the exit code.
pub fn spawn_streaming(
    app: &AppHandle,
    cmd: &str,
    args: &[String],
    cancel_flag: Arc<AtomicBool>,
    event_name: &str,
) -> Result<i32, AppError> {
    let mut command = Command::new(cmd);
    command
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    // Prevent console window on Windows
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }

    let mut child: Child = command.spawn().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::Other(format!("'{}' not found. Make sure it is installed.", cmd))
        } else {
            AppError::Io(e)
        }
    })?;

    // Read stdout in a thread
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let app_clone = app.clone();
    let event = event_name.to_string();
    let cancel = cancel_flag.clone();

    let progress_event = if event_name == "download-output" {
        Some("download-progress".to_string())
    } else {
        None
    };

    // Stream stdout
    let stdout_handle = if let Some(stdout) = stdout {
        let app = app_clone.clone();
        let evt = event.clone();
        let cancel = cancel.clone();
        let prog_evt = progress_event.clone();
        Some(std::thread::spawn(move || {
            let reader = std::io::BufReader::new(stdout);
            for line in reader.lines() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(line) = line {
                    // Parse yt-dlp progress if applicable
                    if let Some(ref pe) = prog_evt {
                        if line.contains('%') && (line.contains("ETA") || line.contains("at")) {
                            if let Some(progress) = parse_ytdlp_progress(&line) {
                                let _ = app.emit(pe, progress);
                            }
                        }
                    }
                    let _ = app.emit(&evt, LinePayload { line });
                }
            }
        }))
    } else {
        None
    };

    // Stream stderr
    let stderr_handle = if let Some(stderr) = stderr {
        let app = app_clone;
        let evt = event;
        let cancel = cancel.clone();
        Some(std::thread::spawn(move || {
            let reader = std::io::BufReader::new(stderr);
            for line in reader.lines() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(line) = line {
                    let _ = app.emit(&evt, LinePayload { line });
                }
            }
        }))
    } else {
        None
    };

    // Wait for process, checking cancel flag periodically
    loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            if let Some(h) = stdout_handle {
                let _ = h.join();
            }
            if let Some(h) = stderr_handle {
                let _ = h.join();
            }
            return Err(AppError::Cancelled);
        }

        match child.try_wait() {
            Ok(Some(status)) => {
                if let Some(h) = stdout_handle {
                    let _ = h.join();
                }
                if let Some(h) = stderr_handle {
                    let _ = h.join();
                }
                return Ok(status.code().unwrap_or(-1));
            }
            Ok(None) => {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            Err(e) => return Err(AppError::Io(e)),
        }
    }
}

/// Parse yt-dlp progress line like "[download]  45.2% of 128.50MiB at 12.3MiB/s ETA 00:05"
fn parse_ytdlp_progress(line: &str) -> Option<ProgressPayload> {
    // Find percentage
    let percent = line
        .split_whitespace()
        .find(|s| s.ends_with('%'))?
        .trim_end_matches('%')
        .parse::<f64>()
        .ok()?;

    // Find ETA
    let eta = line
        .split("ETA")
        .nth(1)
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    Some(ProgressPayload { percent, eta })
}
