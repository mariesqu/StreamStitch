use std::io;
use std::path::Path;
use std::process::{Command, Stdio};

/// Selects the file in Finder or Explorer. Opens its folder on Linux.
pub fn show_file(path: &Path) -> io::Result<()> {
    // The file managers do not all say that it is gone.
    path.metadata()?;
    start(command(path)).map(drop)
}

#[cfg(target_os = "macos")]
fn command(path: &Path) -> Command {
    let mut command = Command::new("open");
    command.arg("-R").arg(path);
    command
}

#[cfg(windows)]
fn command(path: &Path) -> Command {
    use std::os::windows::process::CommandExt;
    let mut command = Command::new("explorer");
    command.raw_arg(select_argument(&path.to_string_lossy()));
    command
}

#[cfg(all(unix, not(target_os = "macos")))]
fn command(path: &Path) -> Command {
    let mut command = Command::new("xdg-open");
    command.arg(path.parent().unwrap_or(path));
    command
}

/// Explorer wants quotes around the path only, where `Command` would put them
/// around the whole argument, and it does not know `/`.
#[cfg(any(windows, test))]
fn select_argument(path: &str) -> String {
    format!("/select,\"{}\"", path.replace('/', "\\"))
}

/// Starts a program without waiting for it. Returns its process id. Its exit
/// code is ignored: that of Explorer is never 0.
fn start(mut command: Command) -> io::Result<u32> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let id = child.id();
    // On Unix, a child that nobody waits for stays as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_gets_a_quoted_path_with_backslashes() {
        assert_eq!(
            select_argument("C:/My videos\\a, b.mp4"),
            r#"/select,"C:\My videos\a, b.mp4""#
        );
    }

    #[cfg(unix)]
    #[test]
    fn asks_the_file_manager() {
        let command = command(Path::new("/a b/c.mp4"));
        let args: Vec<_> = command.get_args().collect();
        if cfg!(target_os = "macos") {
            assert_eq!(command.get_program(), "open");
            assert_eq!(args, ["-R", "/a b/c.mp4"]);
        } else {
            assert_eq!(command.get_program(), "xdg-open");
            assert_eq!(args, ["/a b"]);
        }
    }

    #[test]
    fn a_file_that_is_gone_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let err = show_file(&tmp.path().join("gone.mp4")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
    }

    #[cfg(unix)]
    #[test]
    fn does_not_wait_and_leaves_no_zombie() {
        use std::time::{Duration, Instant};
        let begin = Instant::now();
        let mut command = Command::new("/bin/sleep");
        command.arg("1");
        let pid = start(command).unwrap() as libc::pid_t;
        assert!(begin.elapsed() < Duration::from_millis(900));
        // A zombie still takes signals. SAFETY: signal 0 only asks.
        while unsafe { libc::kill(pid, 0) } == 0 {
            assert!(begin.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
