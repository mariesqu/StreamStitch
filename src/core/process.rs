use std::ffi::OsString;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use crate::core::error::AppError;

/// How often a running process is checked for its end and for a cancel.
const POLL: Duration = Duration::from_millis(50);
/// How long to wait for more output once the process has ended.
const LAST_OUTPUT: Duration = Duration::from_secs(1);
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Asks a running operation to stop. Clones share the same state.
#[derive(Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>, Option<Arc<CancelToken>>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst) || self.1.as_ref().is_some_and(|of| of.is_cancelled())
    }

    /// One that stops with this one, and can be cancelled alone.
    pub(crate) fn part(&self) -> Self {
        Self(Arc::default(), Some(Arc::new(self.clone())))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    Stdout,
    Stderr,
}

/// Runs a program, passes each line of its output to `on_line`, and returns
/// its exit code. A cancel stops the program and everything it started.
pub(crate) fn run(
    program: &Path,
    args: &[OsString],
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(Source, String),
) -> Result<i32, AppError> {
    run_within(None, program, args, cancel, on_line)
}

/// Like `run`, but a program still running after `limit` is stopped, which is
/// an error.
pub(crate) fn run_within(
    limit: Option<Duration>,
    program: &Path,
    args: &[OsString],
    cancel: &CancelToken,
    on_line: &mut dyn FnMut(Source, String),
) -> Result<i32, AppError> {
    let start = Instant::now();
    if cancel.is_cancelled() {
        return Err(AppError::Cancelled);
    }

    // Before the child, so that it is deleted after its end.
    let scratch = Scratch::new();
    let mut command = Command::new(program);
    if let Some(folder) = &scratch.0 {
        // The first is for Unix, the others are for Windows.
        for name in ["TMPDIR", "TMP", "TEMP"] {
            command.env(name, folder);
        }
    }
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Its own group, so that a cancel can kill its children too.
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = command.spawn().map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            AppError::Other(format!(
                "'{}' not found. Make sure it is installed.",
                program.display()
            ))
        } else {
            AppError::Io(e)
        }
    })?;

    // The readers are never joined: a process that outlives the program can
    // keep the pipes open. They end with the pipes, or with this channel.
    let (sender, lines) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        read_lines(stdout, Source::Stdout, sender.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        read_lines(stderr, Source::Stderr, sender);
    }

    let mut status = None;
    loop {
        if cancel.is_cancelled() {
            kill_tree(&mut child);
            return Err(AppError::Cancelled);
        }
        if limit.is_some_and(|limit| start.elapsed() > limit) {
            kill_tree(&mut child);
            let program = program.display();
            return Err(AppError::Other(format!("'{program}' does not answer.")));
        }
        if status.is_none() {
            status = child.try_wait()?;
        }
        let wait = if status.is_some() { LAST_OUTPUT } else { POLL };
        match (lines.recv_timeout(wait), status) {
            (Ok((source, line)), _) => on_line(source, line),
            // A cancel may have come during the last wait.
            (Err(_), Some(_)) if cancel.is_cancelled() => {}
            (Err(_), Some(status)) => return Ok(status.code().unwrap_or(-1)),
            (Err(RecvTimeoutError::Timeout), None) => {}
            // The output is closed but the program still runs.
            (Err(RecvTimeoutError::Disconnected), None) => thread::sleep(POLL),
        }
    }
}

fn read_lines(pipe: impl Read + Send + 'static, source: Source, sender: Sender<(Source, String)>) {
    thread::spawn(move || {
        let mut reader = BufReader::new(pipe);
        let mut line = Vec::new();
        while matches!(reader.read_until(b'\n', &mut line), Ok(n) if n > 0) {
            if line.ends_with(b"\n") {
                line.pop();
                if line.ends_with(b"\r") {
                    line.pop();
                }
            }
            let text = String::from_utf8_lossy(&line).into_owned();
            if sender.send((source, text)).is_err() {
                break;
            }
            line.clear();
        }
    });
}

/// A folder for the temporary files of one program. yt-dlp unpacks itself into
/// 70 MB of them each time, and cannot delete them when it is killed.
struct Scratch(Option<PathBuf>);

impl Scratch {
    /// Without one, the program uses the folder of the system.
    fn new() -> Self {
        let folder = tempfile::Builder::new().prefix("streamstitch-").tempdir();
        Self(folder.ok().map(|folder| folder.keep()))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let Some(folder) = &self.0 else { return };
        // Windows keeps the files of a program for a moment after its end.
        for _ in 0..60 {
            match std::fs::remove_dir_all(folder) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => thread::sleep(POLL),
                _ => return,
            }
        }
    }
}

fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    // SAFETY: a plain system call. The child leads its own process group.
    unsafe {
        libc::kill(-(child.id() as libc::pid_t), libc::SIGKILL);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &child.id().to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Unpacks something as yt-dlp does, says where, and then runs `last`.
    fn unpack(last: &str) -> (&'static str, [OsString; 2]) {
        if cfg!(windows) {
            // From inside the folder, which Windows then does not delete.
            let start = r"mkdir %TMP%\_MEI1& cd /d %TMP%\_MEI1& echo %TMP%& echo %TEMP%";
            ("cmd.exe", ["/C".into(), format!("{start}& {last}").into()])
        } else {
            let start = r#"mkdir "$TMPDIR/_MEI1"; cd "$TMPDIR/_MEI1"; echo "$TMPDIR"; echo "$TMP""#;
            ("/bin/sh", ["-c".into(), format!("{start}; {last}").into()])
        }
    }

    /// Returns the result, and the folders that the program was told to use.
    fn run_unpacked(last: &str, stop: bool) -> (Result<i32, AppError>, Vec<PathBuf>) {
        let (program, args) = unpack(last);
        let cancel = CancelToken::default();
        let mut folders: Vec<PathBuf> = Vec::new();
        let result = run(Path::new(program), &args, &cancel, &mut |_, line| {
            let folder = PathBuf::from(line.trim());
            assert!(folder.join("_MEI1").is_dir(), "{line}");
            folders.push(folder);
            if stop && folders.len() == 2 {
                cancel.cancel();
            }
        });
        (result, folders)
    }

    #[test]
    fn a_program_leaves_nothing_behind() {
        let (result, folders) = run_unpacked("exit 3", false);
        assert_eq!(result.unwrap(), 3);
        assert_eq!(folders.len(), 2);
        assert_eq!(folders[0], folders[1]);
        assert_ne!(folders[0], std::env::temp_dir());
        assert!(!folders[0].exists());
    }

    #[test]
    fn a_program_that_is_stopped_leaves_nothing_behind() {
        let wait = if cfg!(windows) {
            "ping -n 60 127.0.0.1 >nul"
        } else {
            "sleep 60"
        };
        let start = Instant::now();
        let (result, folders) = run_unpacked(wait, true);
        assert!(matches!(result, Err(AppError::Cancelled)));
        assert!(start.elapsed() < Duration::from_secs(20));
        assert!(!folders[0].exists());
        // Another run gets another folder.
        assert_ne!(run_unpacked("exit 0", false).1[0], folders[0]);
    }
}
