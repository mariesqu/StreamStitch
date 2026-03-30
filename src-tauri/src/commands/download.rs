use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, State};

use crate::commands::dependencies::resolve_tool;
use crate::error::AppError;
use crate::process::spawn_streaming;
use crate::AppState;

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOptions {
    pub url: String,
    pub output_dir: String,
    pub quality: String,
    pub format: String,
    pub use_cookies: bool,
    pub cookie_browser: String,
}

#[derive(Clone, serde::Serialize)]
struct LinePayload {
    line: String,
}

#[tauri::command]
pub fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    options: DownloadOptions,
) -> Result<(), AppError> {
    let ytdlp = resolve_tool(&app, "yt-dlp").ok_or(AppError::YtDlpNotFound)?;

    // Reset cancel flag
    state.cancel_flag.lock().unwrap().store(false, Ordering::Relaxed);
    let cancel_flag = state.cancel_flag.lock().unwrap().clone();

    let mut args: Vec<String> = Vec::new();

    // Output template
    let output_template = format!(
        "{}/%(title)s.%(ext)s",
        options.output_dir.replace('\\', "/")
    );
    args.extend(["-o".to_string(), output_template]);

    // Quality and format
    if options.format == "mp3" {
        args.extend([
            "-x".to_string(),
            "--audio-format".to_string(),
            "mp3".to_string(),
        ]);
    } else {
        if options.quality == "best" {
            args.extend(["-f".to_string(), "bv*+ba/b".to_string()]);
        } else {
            args.extend([
                "-f".to_string(),
                format!("bv*[height<={}]+ba/b[height<={}]", options.quality, options.quality),
            ]);
        }
        args.extend([
            "--merge-output-format".to_string(),
            options.format.clone(),
        ]);
    }

    // Cookies
    if options.use_cookies {
        args.extend([
            "--cookies-from-browser".to_string(),
            options.cookie_browser.clone(),
        ]);
    }

    // General options
    args.extend([
        "--no-playlist".to_string(),
        "--progress".to_string(),
        "--newline".to_string(),
        "--no-warnings".to_string(),
        "--encoding".to_string(),
        "utf-8".to_string(),
    ]);

    // URL
    args.push(options.url.clone());

    let _ = app.emit(
        "download-output",
        LinePayload {
            line: format!("Downloading from: {}", options.url),
        },
    );

    let exit_code = spawn_streaming(&app, &ytdlp, &args, cancel_flag, "download-output")?;

    if exit_code != 0 {
        return Err(AppError::ProcessFailed(
            exit_code,
            "yt-dlp exited with an error".to_string(),
        ));
    }

    Ok(())
}

#[tauri::command]
pub fn cancel_operation(state: State<'_, AppState>) {
    state.cancel_flag.lock().unwrap().store(true, Ordering::Relaxed);
}
