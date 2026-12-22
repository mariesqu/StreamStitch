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
const ESCAPED_CHILD: &str = r#"set -m; sleep 60 & echo $! > "$0.pid"; echo started; wait"#;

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
        ffmpeg: None,
    }
}

fn ffmpeg(path: PathBuf) -> Tools {
    Tools {
        ytdlp: None,
        ffmpeg: Some(path),
    }
}

fn options(quality: &str, format: &str) -> DownloadOptions {
    DownloadOptions {
        url: "https://example.com/v".into(),
        output_dir: "/tmp/out".into(),
        quality: quality.into(),
        format: format.into(),
        cookie_browser: None,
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

// ---- download ----

/// The arguments between the output template and the URL, without the ones
/// that are always there.
fn download_args(options: &DownloadOptions, ffmpeg: Option<PathBuf>) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", RECORD_ARGS);
    let tools = Tools {
        ytdlp: Some(tool.clone()),
        ffmpeg,
    };
    download(&tools, options, &CancelToken::default(), &|_| ()).unwrap();

    let args = args_of(&tool);
    assert_eq!(args[..2], ["-o", "/tmp/out/%(title)s.%(ext)s"]);
    let tail = [
        "--no-playlist",
        "--progress",
        "--newline",
        "--no-warnings",
        "--encoding",
        "utf-8",
        "--",
        options.url.as_str(),
    ];
    let middle = args.len() - tail.len();
    assert_eq!(args[middle..], tail);
    args[2..middle].to_vec()
}

#[test]
fn download_arguments() {
    assert_eq!(
        download_args(&options("best", "mp4"), None),
        ["-f", "bv*+ba/b", "--merge-output-format", "mp4"]
    );
    assert_eq!(
        download_args(&options("1080", "mkv"), None),
        [
            "-f",
            "bv*[height<=1080]+ba/b[height<=1080]",
            "--merge-output-format",
            "mkv"
        ]
    );
    assert_eq!(
        download_args(&options("best", "mp3"), None),
        ["-x", "--audio-format", "mp3"]
    );

    let mut with_cookies = options("best", "mp3");
    with_cookies.cookie_browser = Some("firefox".into());
    with_cookies.url = "-U".into();
    assert_eq!(
        download_args(&with_cookies, None),
        [
            "-x",
            "--audio-format",
            "mp3",
            "--cookies-from-browser",
            "firefox"
        ]
    );
}

#[test]
fn only_a_bundled_ffmpeg_is_given_to_ytdlp() {
    let audio = options("best", "mp3");
    assert_eq!(
        download_args(&audio, Some("/app/bin/ffmpeg".into()))[3..],
        ["--ffmpeg-location", "/app/bin/ffmpeg"]
    );
    // Found in PATH.
    assert_eq!(download_args(&audio, Some("ffmpeg".into())).len(), 3);
}

#[test]
fn download_reports_progress_and_output() {
    let tmp = tempfile::tempdir().unwrap();
    // The third line is not valid UTF-8, the last one has no line end.
    let tool = script(
        tmp.path(),
        "yt-dlp",
        r"printf '[download]  45.2%% of 10MiB at 1MiB/s ETA 00:05\n'
printf 'windows line\r\n'
printf 'caf\351 ok\n'
printf 'last'",
    );
    let events = Events::default();
    download(
        &ytdlp(tool),
        &options("best", "mp4"),
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();

    assert_eq!(
        events.all(),
        [
            log("Downloading from: https://example.com/v"),
            Event::DownloadProgress {
                percent: 45.2,
                eta: "00:05".into()
            },
            log("[download]  45.2% of 10MiB at 1MiB/s ETA 00:05"),
            log("windows line"),
            log("caf\u{fffd} ok"),
            log("last"),
        ]
    );
}

#[test]
fn a_failed_download_gives_the_exit_code() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", "echo 'ERROR: 50% at' >&2; exit 7");
    let events = Events::default();
    let err = download(
        &ytdlp(tool),
        &options("best", "mp4"),
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap_err();

    assert!(matches!(err, AppError::ProcessFailed(7, _)));
    assert_eq!(
        err.to_string(),
        "Process failed with exit code 7: yt-dlp exited with an error"
    );
    // Errors are logged, and never read as progress.
    assert_eq!(events.all()[1..], [log("ERROR: 50% at")]);
}

#[test]
fn children_get_no_input() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "yt-dlp", "cat; echo end");
    let events = Events::default();
    download(
        &ytdlp(tool),
        &options("best", "mp4"),
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();
    assert_eq!(events.all()[1..], [log("end")]);
}

#[test]
fn missing_tools_are_reported() {
    let none = Tools::default();
    let cancel = CancelToken::default();
    let events = Events::default();
    let emit = |e| events.push(e);
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");

    let err = download(&none, &options("best", "mp4"), &cancel, &emit).unwrap_err();
    assert_eq!(
        err.to_string(),
        "yt-dlp not found. Install it or check your PATH."
    );
    let err = merge(&none, &merge_options(tmp.path(), true), &cancel, &emit).unwrap_err();
    assert_eq!(
        err.to_string(),
        "FFmpeg not found. Install it or check your PATH."
    );
    let err = batch_merge(&none, &[], &out, &cancel, &emit).unwrap_err();
    assert!(matches!(err, AppError::FfmpegNotFound));
    assert!(!out.exists());
    assert_eq!(events.all(), []);

    // Removed after the lookup.
    let gone = ytdlp("/nowhere/yt-dlp".into());
    let err = download(&gone, &options("best", "mp4"), &cancel, &emit).unwrap_err();
    assert_eq!(
        err.to_string(),
        "'/nowhere/yt-dlp' not found. Make sure it is installed."
    );
}

// ---- merge ----

const GOOD: &[u8] = b"\0\0\0\x1cftypdata";

fn padded() -> Vec<u8> {
    [&[0xff; 9], GOOD].concat()
}

fn merge_options(dir: &Path, fix_headers: bool) -> MergeOptions {
    let options = MergeOptions {
        video_path: dir.join("in video.m4s"),
        audio_path: dir.join("in audio.m4s"),
        output_path: dir.join("result.mp4"),
        fix_headers,
    };
    fs::write(&options.video_path, padded()).unwrap();
    fs::write(&options.audio_path, padded()).unwrap();
    options
}

#[test]
fn merge_fixes_headers_and_gives_the_size() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let options = merge_options(tmp.path(), true);
    let events = Events::default();
    let size = merge(
        &ffmpeg(tool.clone()),
        &options,
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();

    assert_eq!(size, 1.0);
    assert_eq!(fs::read(beside(&tool, "video")).unwrap(), GOOD);
    assert_eq!(fs::read(beside(&tool, "audio")).unwrap(), GOOD);
    assert_eq!(fs::read(&options.video_path).unwrap(), padded());
    assert_eq!(
        events.all(),
        [
            log("Fixing video M4S header..."),
            log("Fixing audio M4S header..."),
            log("Running FFmpeg merge..."),
        ]
    );
}

#[test]
fn merge_can_leave_the_headers_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let options = merge_options(tmp.path(), false);
    let events = Events::default();
    merge(
        &ffmpeg(tool.clone()),
        &options,
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();

    let text = |path: &Path| path.to_str().unwrap().to_string();
    assert_eq!(
        args_of(&tool),
        [
            "-i",
            &text(&options.video_path),
            "-i",
            &text(&options.audio_path),
            "-c:v",
            "copy",
            "-c:a",
            "copy",
            "-shortest",
            "-y",
            &text(&options.output_path),
        ]
    );
    assert_eq!(events.all(), [log("Running FFmpeg merge...")]);
}

#[test]
fn a_failed_merge_gives_the_exit_code() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let options = merge_options(tmp.path(), false);
    fs::write(&options.video_path, "BAD").unwrap();
    let events = Events::default();
    let err = merge(&ffmpeg(tool), &options, &CancelToken::default(), &|e| {
        events.push(e)
    })
    .unwrap_err();

    assert_eq!(
        err.to_string(),
        "Process failed with exit code 3: FFmpeg merge failed"
    );
    assert_eq!(
        events.all(),
        [log("Running FFmpeg merge..."), log("bad input")]
    );
}

// ---- batch ----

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

#[test]
fn a_batch_goes_on_after_a_failure() {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), "ffmpeg", FAKE_FFMPEG);
    let pairs = [
        cache_pair(tmp.path(), "1", "One", GOOD),
        cache_pair(tmp.path(), "2", "Two", b"BAD"),
        cache_pair(tmp.path(), "3", r#"视频 a/b\c:d?"e" (x)-_1.5"#, &padded()),
    ];
    let out = tmp.path().join("new/out");
    let events = Events::default();
    let result = batch_merge(
        &ffmpeg(tool.clone()),
        &pairs,
        &out,
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();

    assert_eq!(result, BatchResult { ok: 2, failed: 1 });
    let mut names: Vec<_> = fs::read_dir(&out)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["One.mp4", "视频 a_b_c_d__e_ _x_-_1.5.mp4"]);
    // The last pair had a padded video.
    assert_eq!(fs::read(beside(&tool, "video")).unwrap(), GOOD);

    let progress = |current: u32, ok| Event::BatchProgress {
        current,
        total: 3,
        title: pairs[current as usize - 1].title.clone(),
        ok,
    };
    assert_eq!(
        events.all(),
        [
            log("[1/3] One"),
            progress(1, true),
            log("  Done (1.0 MB)"),
            log("[2/3] Two"),
            log("bad input"),
            progress(2, false),
            log("  Failed"),
            log(&format!("[3/3] {}", pairs[2].title)),
            progress(3, true),
            log("  Done (1.0 MB)"),
        ]
    );
}

// ---- cancel ----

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

/// Cancels `run` when its tool says that it started, and checks that it stops
/// at once. Returns the events.
fn cancel_when_started(run: impl FnOnce(&CancelToken, Emit) -> Result<(), AppError>) -> Vec<Event> {
    let cancel = CancelToken::default();
    let cancelled_at = Mutex::new(None);
    let events = Events::default();
    let result = run(&cancel, &|e| {
        if e == log("started") {
            *cancelled_at.lock().unwrap() = Some(Instant::now());
            cancel.cancel();
        }
        events.push(e);
    });
    let cancelled_at = cancelled_at.lock().unwrap().expect("never started");
    assert!(cancelled_at.elapsed() < Duration::from_secs(2));
    assert!(matches!(result, Err(AppError::Cancelled)));
    events.all()
}

fn setup(name: &str, body: &str) -> (TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let tool = script(tmp.path(), name, body);
    (tmp, tool)
}

#[test]
fn cancel_stops_a_download_and_its_children() {
    let (_tmp, tool) = setup("yt-dlp", SLEEPING_CHILD);
    cancel_when_started(|cancel, emit| {
        download(&ytdlp(tool.clone()), &options("best", "mp4"), cancel, emit)
    });
    assert_dies(child_pid(&tool));
}

#[test]
fn cancel_stops_a_batch_even_on_its_last_pair() {
    let (tmp, tool) = setup("ffmpeg", SLEEPING_CHILD);
    let pairs = [cache_pair(tmp.path(), "1", "One", GOOD)];
    let events = cancel_when_started(|cancel, emit| {
        batch_merge(&ffmpeg(tool.clone()), &pairs, tmp.path(), cancel, emit).map(|_| ())
    });
    assert_dies(child_pid(&tool));
    // Not reported as a failure.
    assert_eq!(events, [log("[1/1] One"), log("started")]);
}

#[test]
fn cancel_does_not_wait_for_a_process_that_keeps_the_output_open() {
    let (_tmp, tool) = setup("yt-dlp", ESCAPED_CHILD);
    cancel_when_started(|cancel, emit| {
        download(&ytdlp(tool.clone()), &options("best", "mp4"), cancel, emit)
    });
    let pid = child_pid(&tool);
    assert!(is_alive(pid), "the test needs a child that survives");
    unsafe { libc::kill(pid, libc::SIGKILL) };
}

#[test]
fn the_end_does_not_wait_for_a_process_that_keeps_the_output_open() {
    let (_tmp, tool) = setup("yt-dlp", r#"sleep 60 & echo $! > "$0.pid"; echo bye"#);
    let events = Events::default();
    let start = Instant::now();
    download(
        &ytdlp(tool.clone()),
        &options("best", "mp4"),
        &CancelToken::default(),
        &|e| events.push(e),
    )
    .unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(events.all()[1..], [log("bye")]);
    unsafe { libc::kill(child_pid(&tool), libc::SIGKILL) };
}

#[test]
fn a_cancelled_token_starts_nothing() {
    let (_tmp, tool) = setup("yt-dlp", RECORD_ARGS);
    let cancel = CancelToken::default();
    cancel.clone().cancel();
    let result = download(
        &ytdlp(tool.clone()),
        &options("best", "mp4"),
        &cancel,
        &|_| (),
    );
    assert!(matches!(result, Err(AppError::Cancelled)));
    assert!(!beside(&tool, "args").exists());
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
fn an_update_is_used_by_the_next_download() {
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

    let video = options("best", "mp4");
    download(&ytdlp(update.ytdlp), &video, &cancel, &|_| ()).unwrap();
    assert!(args_of(&copy).contains(&video.url));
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
