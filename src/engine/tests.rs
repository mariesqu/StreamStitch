//! Runs the operations against small shell scripts in place of the real tools.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tempfile::TempDir;

use super::*;
use crate::core::cache_scanner::CachePair;
use crate::core::error::AppError;
use crate::core::process::CancelToken;
use crate::core::tools::Tools;
use crate::core::version::Version;
use crate::test_server::{fake_ytdlp, Release, Server, ASSET};

mod jobs;

/// Saves its arguments, one per line, in `<script>.args`.
const RECORD_ARGS: &str = r#"printf '%s\n' "$@" > "$0.args""#;

/// Copies its inputs next to the script and writes 1 MiB to the output.
/// Fails when the video contains BAD.
const FAKE_FFMPEG: &str = r#"
printf '%s\n' "$@" >> "$0.args"
cp "$2" "$0.video"; cp "$4" "$0.audio"
if grep -q BAD "$2"; then echo "bad input" >&2; exit 3; fi
for out; do :; done
dd if=/dev/zero of="$out" bs=1048576 count=1 2>/dev/null
"#;

/// Starts a child that sleeps, and waits for it, as yt-dlp does.
const SLEEPING_CHILD: &str = r#"sleep 60 & echo $! > "$0.pid"; echo started; wait"#;

/// The same, with the child in another process group: it survives the kill and
/// keeps the output pipes open.
const ESCAPED_CHILD: &str = r#"child='echo $$ > "$0.pid"; exec sleep 60'
if command -v setsid >/dev/null; then setsid sh -c "$child" "$0" & # Linux
else set -m; sh -c "$child" "$0" & fi # macOS
while [ ! -s "$0.pid" ]; do sleep 0.01; done # it has left the group
echo started; wait"#;

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    // Written by another process: if this one had the file open while another
    // test forks, running the script could fail with "text file busy".
    let mut child = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$1" && chmod +x "$1""#, "sh"])
        .arg(&path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let text = format!("#!/bin/sh\n{body}\n");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
    path
}

fn beside(script: &Path, extension: &str) -> PathBuf {
    PathBuf::from(format!("{}.{extension}", script.display()))
}

fn args_of(script: &Path) -> Vec<String> {
    let text = fs::read_to_string(beside(script, "args")).unwrap();
    text.lines().map(str::to_string).collect()
}

fn ytdlp(path: PathBuf) -> Tools {
    Tools {
        ytdlp: Some(path),
        ffmpeg: Some("ffmpeg".into()), // found in PATH
    }
}

fn ffmpeg(path: PathBuf) -> Tools {
    Tools {
        ytdlp: None,
        ffmpeg: Some(path),
    }
}

fn log(line: &str) -> Event {
    Event::Log(line.into())
}

#[derive(Default)]
struct Events(Mutex<Vec<Event>>);

impl Events {
    fn push(&self, event: Event) {
        self.0.lock().unwrap().push(event);
    }

    fn all(&self) -> Vec<Event> {
        self.0.lock().unwrap().clone()
    }
}

// ---- the parts that the tests share ----

const GOOD: &[u8] = b"\0\0\0\x1cftypdata";

fn padded() -> Vec<u8> {
    [&[0xff; 9], GOOD].concat()
}

fn cache_pair(dir: &Path, name: &str, title: &str, video: &[u8]) -> CachePair {
    let pair = CachePair {
        video_path: dir.join(format!("{name}-video.m4s")),
        audio_path: dir.join(format!("{name}-audio.m4s")),
        title: title.into(),
    };
    fs::write(&pair.video_path, video).unwrap();
    fs::write(&pair.audio_path, GOOD).unwrap();
    pair
}

fn child_pid(tool: &Path) -> i32 {
    let text = fs::read_to_string(beside(tool, "pid")).unwrap();
    text.trim().parse().unwrap()
}

fn is_alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn assert_dies(pid: i32) {
    let start = Instant::now();
    while is_alive(pid) {
        assert!(start.elapsed() < Duration::from_secs(2), "{pid} still runs");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn setup(name: &str, body: &str) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), name, body);
    (tmp, tool)
}

// ---- update ----

fn version(text: &str) -> Version {
    Version::parse(text).unwrap()
}

fn update_options(server: &Server, tmp: &TempDir) -> UpdateOptions {
    UpdateOptions {
        releases_url: server.url.clone(),
        folder: tmp.path().join("data/updates"),
    }
}

/// An app with a bundled yt-dlp and an earlier update, in that order.
fn installed(bundled: &str, copy: &str) -> (TempDir, Tools, PathBuf) {
    let (tmp, tool) = setup("yt-dlp", &fake_ytdlp(bundled));
    let updates = tmp.path().join("data/updates");
    fs::create_dir_all(&updates).unwrap();
    let copy = script(&updates, "yt-dlp", &fake_ytdlp(copy));
    (tmp, ytdlp(tool), copy)
}

fn files_in(dir: &Path) -> Vec<String> {
    let entries = fs::read_dir(dir).unwrap();
    entries
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect()
}

/// Updates an app whose copy is 2026.2.2, and checks that this changes nothing.
fn failed_update(
    release: Release,
    on_event: impl Fn(&Event, &CancelToken) + Sync,
) -> (AppError, Server) {
    let server = Server::start(release);
    let (tmp, tools, copy) = installed("2026.01.01", "2026.02.02");
    let before = fs::read(&copy).unwrap();
    let options = update_options(&server, &tmp);
    let cancel = CancelToken::default();
    let err = update_ytdlp(&tools, &options, &cancel, &|e| on_event(&e, &cancel)).unwrap_err();

    assert_eq!(files_in(&options.folder), ["yt-dlp"], "{err}");
    assert_eq!(fs::read(&copy).unwrap(), before, "{err}");
    let newest = tools.newest_ytdlp(&options.folder, &CancelToken::default());
    assert_eq!(newest.unwrap(), Some((copy, version("2026.02.02"))));
    (err, server)
}

#[test]
fn an_update_is_used_by_the_next_job() {
    let server = Server::start(Release::new("2026.12.12"));
    let (tmp, tool) = setup("yt-dlp", &fake_ytdlp("2026.02.04"));
    let updates = update_options(&server, &tmp);
    let events = Events::default();
    let cancel = CancelToken::default();
    let update =
        update_ytdlp(&ytdlp(tool.clone()), &updates, &cancel, &|e| events.push(e)).unwrap();

    let copy = updates.folder.join("yt-dlp");
    assert!(update.updated);
    assert_eq!(update.version, version("2026.12.12"));
    assert_eq!(update.ytdlp, copy);
    assert_eq!(files_in(&updates.folder), ["yt-dlp"]);
    assert_eq!(
        events.all(),
        [
            log("Looking for a newer yt-dlp..."),
            log("In use: 2026.02.04"),
            log("Latest: 2026.12.12"),
            log("Downloading yt-dlp 2026.12.12..."),
            Event::UpdateProgress { percent: 100.0 },
            log("Checking the new yt-dlp..."),
        ]
    );
    assert_eq!(
        server.requests(),
        [
            "/latest",
            "/download/2026.12.12/SHA2-256SUMS",
            &format!("/download/2026.12.12/{ASSET}"),
            "/files/1",
        ]
    );

    // The fake one saves nothing, which is an error.
    let _ = look_up(&ytdlp(update.ytdlp), "a link", None, &cancel, &|_| ());
    assert!(args_of(&copy).contains(&"a link".into()));
    assert!(!beside(&tool, "args").exists());
}

#[test]
fn an_update_replaces_the_one_before() {
    let server = Server::start(Release::new("2026.12.12"));
    let (tmp, tools, copy) = installed("2026.01.01", "2026.02.02");
    let updates = update_options(&server, &tmp);
    let cancel = CancelToken::default();
    assert!(
        update_ytdlp(&tools, &updates, &cancel, &|_| ())
            .unwrap()
            .updated
    );
    let newest = tools.newest_ytdlp(&updates.folder, &cancel).unwrap();
    assert_eq!(newest, Some((copy, version("2026.12.12"))));
}

#[test]
fn an_update_installs_a_missing_ytdlp() {
    let server = Server::start(Release::new("2026.12.12"));
    let tmp = tempfile::tempdir().unwrap();
    let updates = update_options(&server, &tmp);
    let events = Events::default();
    let update = update_ytdlp(&Tools::default(), &updates, &CancelToken::default(), &|e| {
        events.push(e)
    })
    .unwrap();
    assert!(update.updated);
    assert_eq!(update.ytdlp, updates.folder.join("yt-dlp"));
    assert_eq!(events.all()[1], log("In use: none"));
}

#[test]
fn nothing_is_downloaded_when_ytdlp_is_current() {
    // The second one is newer than the latest release, as a nightly build is.
    for in_use in ["2026.12.12", "2026.12.12.1"] {
        let server = Server::start(Release::new("2026.12.12"));
        let (tmp, tools, copy) = installed("2026.01.01", in_use);
        let updates = update_options(&server, &tmp);
        let update = update_ytdlp(&tools, &updates, &CancelToken::default(), &|_| ()).unwrap();
        assert!(!update.updated);
        assert_eq!(update.version, version(in_use));
        assert_eq!(update.ytdlp, copy);
        assert_eq!(server.requests(), ["/latest"]);
    }
}

#[test]
fn a_failed_update_changes_nothing() {
    let good = || Release::new("2026.12.12");
    let failure = |release| failed_update(release, |_, _| ()).0.to_string();

    let mut release = good();
    release.sums = format!("{}  {ASSET}\n", "a".repeat(64));
    assert_eq!(
        failure(release),
        "The downloaded yt-dlp is damaged: its checksum is wrong."
    );

    let mut release = good();
    release.sums = release.sums.replace(ASSET, "other");
    let no_checksum = format!("The release has no checksum for {ASSET}.");
    assert_eq!(failure(release), no_checksum);

    // Longer than any list of checksums.
    let mut release = good();
    release.sums.insert_str(0, &"#\n".repeat(1 << 20));
    let message = failure(release);
    assert!(message.starts_with("Could not get http://"), "{message}");

    for broken in ["/latest", "/download/2026.12.12/SHA2-256SUMS", "/files/1"] {
        let mut release = good();
        release.broken = Some(broken);
        let message = failure(release);
        assert!(message.starts_with("Could not get http://"), "{message}");
        assert!(message.ends_with(": http status: 500"), "{message}");
    }

    for file in ["exit 1", "echo 2026.12.12; exit 1", "echo hello"] {
        assert_eq!(
            failure(Release::with_file("2026.12.12", file)),
            "The downloaded yt-dlp does not work here."
        );
    }
    assert_eq!(
        failure(Release::with_file("2026.12.12", "echo 2026.12.11")),
        "The downloaded yt-dlp is version 2026.12.11, not 2026.12.12."
    );
}

#[test]
fn a_malformed_tag_is_refused() {
    for tag in [
        "nightly",
        "../../../x",
        "2026.12.12/../x",
        "2026.12.12?x",
        "",
    ] {
        let (err, server) = failed_update(Release::new(tag), |_, _| ());
        assert_eq!(
            err.to_string(),
            "The latest yt-dlp release has no usable version."
        );
        assert_eq!(server.requests(), ["/latest"]);
    }
}

#[test]
fn only_a_test_server_can_do_without_https() {
    let tmp = tempfile::tempdir().unwrap();
    for url in ["http://github.com/x", "http://127.0.0.1.example.com:1"] {
        let updates = UpdateOptions {
            releases_url: url.into(),
            folder: tmp.path().join("updates"),
        };
        let err = update_ytdlp(
            &Tools::default(),
            &updates,
            &CancelToken::default(),
            &|_| (),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("https"), "{err}");
        assert!(!updates.folder.exists());
    }
}

#[test]
fn cancel_stops_an_update() {
    // While the server sends nothing more.
    let mut stalled = Release::new("2026.12.12");
    stalled.stall = true;
    // While the new file is asked for its version.
    let slow = Release::with_file("2026.12.12", "sleep 60");

    for (release, moment) in [
        (stalled, "Downloading yt-dlp 2026.12.12..."),
        (slow, "Checking the new yt-dlp..."),
    ] {
        let cancelled_at = Mutex::new(None);
        let (err, _) = failed_update(release, |event, cancel| {
            if *event == log(moment) {
                let (cancel, now) = (cancel.clone(), Instant::now());
                *cancelled_at.lock().unwrap() = Some(now);
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    cancel.cancel();
                });
            }
        });
        assert!(matches!(err, AppError::Cancelled), "{err}");
        let cancelled_at = cancelled_at.lock().unwrap().expect(moment);
        assert!(cancelled_at.elapsed() < Duration::from_secs(5));
    }
}

#[test]
fn the_newest_ytdlp_that_works_is_used() {
    let newest = |bundled: &str, copy: &str| {
        let (_tmp, tools, copy) = installed(bundled, copy);
        let found = tools
            .newest_ytdlp(copy.parent().unwrap(), &CancelToken::default())
            .unwrap();
        found.map(|(path, version)| (path == copy, version.to_string()))
    };
    let bundled = |version: &str| Some((false, version.to_string()));
    let copy = |version: &str| Some((true, version.to_string()));

    assert_eq!(newest("2026.3.3", "2026.12.12"), copy("2026.12.12"));
    // After an upgrade of the app.
    assert_eq!(newest("2027.1.1", "2026.12.12"), bundled("2027.1.1"));
    assert_eq!(newest("2026.12.12", "2026.12.12"), bundled("2026.12.12"));
    assert_eq!(newest("2026.3.3", "broken"), bundled("2026.3.3"));
    assert_eq!(
        newest("2026.3.3", "2026.12.12; exit 1"),
        bundled("2026.3.3")
    );
    assert_eq!(newest("broken", "2026.3.3"), copy("2026.3.3"));
    assert_eq!(newest("broken", "broken"), None);
}
