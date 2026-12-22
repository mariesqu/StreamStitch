//! Drives the window as a user does, with small scripts in place of yt-dlp
//! and ffmpeg.

use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Model};
use streamstitch::core::tools::Tools;

use super::controller::Controller;
use super::headless::{click, init, picture, press, save_picture, settle};
use super::{App, LineKind, MainWindow, Tab};

struct Ui {
    window: MainWindow,
    controller: Rc<Controller>,
}

impl Ui {
    fn new(tools: Tools) -> Self {
        init();
        let window = MainWindow::new().unwrap();
        // The tests drain the messages themselves.
        let controller = Controller::new(&window, tools, || ());
        window.show().unwrap();
        settle();
        Self { window, controller }
    }

    fn app(&self) -> App<'_> {
        self.window.global::<App>()
    }

    fn log(&self) -> Vec<String> {
        self.app().get_log().iter().map(|l| l.text.into()).collect()
    }

    /// Show messages until `done`, or fail after ten seconds.
    fn wait_until(&self, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(&self.app()) {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?}",
                self.log()
            );
            std::thread::sleep(Duration::from_millis(10));
            self.app().invoke_drain();
        }
    }

    fn start_and_finish(&self) {
        self.app().invoke_start();
        assert!(self.app().get_processing());
        self.wait_until(|app| !app.get_processing());
    }
}

#[cfg(unix)]
fn script(folder: &Path, name: &str, body: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = folder.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Some(path)
}

fn m4s_pair(folder: &Path, title: &str) {
    std::fs::create_dir_all(folder).unwrap();
    std::fs::write(folder.join("video.m4s"), b"\0\0\0\x1cftypvideo").unwrap();
    std::fs::write(folder.join("audio.m4s"), b"\0\0\0\x1cftypaudio").unwrap();
    std::fs::write(
        folder.join("entry.json"),
        format!(r#"{{"title":"{title}"}}"#),
    )
    .unwrap();
}

#[test]
fn starts_ready_on_the_download_tab() {
    let ui = Ui::new(Tools {
        ytdlp: Some("yt-dlp".into()),
        ffmpeg: None,
    });
    let app = ui.app();
    assert!(app.get_tab() == Tab::Download);
    assert_eq!(app.get_status(), "Ready");
    assert!(app.get_ytdlp_found());
    assert!(!app.get_ffmpeg_found());
    assert!(!app.get_processing());
}

#[test]
fn asks_for_what_is_missing() {
    let ui = Ui::new(Tools::default());
    let app = ui.app();

    app.invoke_start();
    assert_eq!(ui.log(), ["Error: Please paste a video URL."]);

    app.set_url("https://example.com/v".into());
    app.invoke_start();
    assert_eq!(ui.log(), ["Error: Please select an output folder."]);

    app.set_tab(Tab::Merge);
    app.invoke_start();
    assert_eq!(
        ui.log(),
        ["Error: Please select video, audio, and output files."]
    );

    app.set_tab(Tab::Batch);
    app.invoke_start();
    assert_eq!(ui.log(), ["Error: Scan a folder first."]);
    assert!(!app.get_processing());
}

#[test]
fn a_missing_tool_is_an_error() {
    let ui = Ui::new(Tools::default());
    let app = ui.app();
    app.set_url("https://example.com/v".into());
    app.set_download_folder("/tmp".into());
    ui.start_and_finish();
    assert_eq!(
        ui.log(),
        ["Error: yt-dlp not found. Install it or check your PATH."]
    );
    assert_eq!(app.get_status(), "Error");
    assert!(app.get_log().row_data(0).unwrap().kind == LineKind::Bad);
}

#[cfg(unix)]
#[test]
fn downloads_and_shows_progress() {
    let dir = tempfile::tempdir().unwrap();
    let ui = Ui::new(Tools {
        ytdlp: script(
            dir.path(),
            "yt-dlp",
            "echo '[download]  45.2% of 128.50MiB at 12.3MiB/s ETA 00:05'
             while [ ! -e \"$(dirname \"$0\")/go\" ]; do sleep 0.05; done",
        ),
        ffmpeg: None,
    });
    let app = ui.app();
    app.set_url(" https://example.com/v ".into());
    app.set_download_folder(dir.path().to_string_lossy().as_ref().into());
    app.invoke_start();
    ui.wait_until(|app| app.get_progress() > 45.0);
    assert_eq!(app.get_status(), "Downloading... 45.2% ETA 00:05");

    std::fs::write(dir.path().join("go"), "").unwrap();
    ui.wait_until(|app| !app.get_processing());
    assert_eq!(app.get_status(), "Download complete!");
    assert_eq!(app.get_progress(), -1.0);
    let log = ui.log();
    assert_eq!(log[0], "Downloading from: https://example.com/v");
    assert_eq!(log.last().unwrap(), "\nDownload complete!");
}

#[cfg(unix)]
#[test]
fn cancel_stops_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let ui = Ui::new(Tools {
        ytdlp: script(dir.path(), "yt-dlp", "echo started; sleep 60"),
        ffmpeg: None,
    });
    let app = ui.app();
    app.set_url("https://example.com/v".into());
    app.set_download_folder("/tmp".into());
    app.invoke_start();
    ui.wait_until(|app| app.get_log().row_count() == 2);

    app.invoke_cancel();
    app.invoke_cancel();
    ui.wait_until(|app| !app.get_processing());
    assert_eq!(app.get_status(), "Cancelled");
    assert_eq!(ui.log()[2..], ["Operation cancelled by user."]);
}

#[cfg(unix)]
#[test]
fn closing_the_app_stops_the_download() {
    let dir = tempfile::tempdir().unwrap();
    let ui = Ui::new(Tools {
        ytdlp: script(dir.path(), "yt-dlp", "sleep 60"),
        ffmpeg: None,
    });
    ui.app().set_url("https://example.com/v".into());
    ui.app().set_download_folder("/tmp".into());
    ui.app().invoke_start();
    let start = Instant::now();
    ui.controller.shut_down();
    assert!(start.elapsed() < Duration::from_secs(5));
}

#[cfg(unix)]
#[test]
fn merges_two_files() {
    let dir = tempfile::tempdir().unwrap();
    m4s_pair(dir.path(), "one");
    let ui = Ui::new(Tools {
        ytdlp: None,
        // The output is the last argument.
        ffmpeg: script(
            dir.path(),
            "ffmpeg",
            "for out; do :; done; head -c 2097152 /dev/zero > \"$out\"",
        ),
    });
    let app = ui.app();
    app.set_tab(Tab::Merge);
    ui.controller.video_picked(&dir.path().join("video.m4s"));
    let output = dir.path().join("video_merged.mp4");
    assert_eq!(app.get_merge_output(), output.to_string_lossy().as_ref());
    app.set_audio_path(
        dir.path()
            .join("audio.m4s")
            .to_string_lossy()
            .as_ref()
            .into(),
    );
    ui.start_and_finish();
    assert_eq!(app.get_status(), "Done! 2.0 MB");
    assert_eq!(ui.log().last().unwrap(), "\nMerged! (2.0 MB)");
    assert!(output.exists());
}

#[test]
fn a_chosen_output_is_kept() {
    let ui = Ui::new(Tools::default());
    ui.app().set_merge_output("mine.mp4".into());
    ui.controller.video_picked(Path::new("/videos/a.b.mkv"));
    assert_eq!(ui.app().get_merge_output(), "mine.mp4");
}

#[cfg(unix)]
#[test]
fn scans_and_merges_a_folder() {
    let dir = tempfile::tempdir().unwrap();
    let cache = dir.path().join("cache");
    m4s_pair(&cache.join("1"), "good");
    m4s_pair(&cache.join("2"), "broken");
    let ui = Ui::new(Tools {
        ytdlp: None,
        ffmpeg: script(
            dir.path(),
            "ffmpeg",
            "for out; do :; done; case \"$out\" in *broken*) exit 1;; esac; echo x > \"$out\"",
        ),
    });
    let app = ui.app();
    app.set_tab(Tab::Batch);
    app.set_cache_folder(cache.to_string_lossy().as_ref().into());
    app.invoke_scan();
    ui.wait_until(|app| !app.get_scanning());
    assert_eq!(app.get_status(), "Found 2 pairs");
    assert_eq!(app.get_pairs().row_count(), 2);
    let output = cache.join("merged_output");
    assert_eq!(app.get_batch_output(), output.to_string_lossy().as_ref());

    ui.start_and_finish();
    assert_eq!(app.get_status(), "Batch done: 1 OK, 1 failed");
    assert!(output.join("good.mp4").exists());
}

#[test]
fn a_scan_that_finds_nothing_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let ui = Ui::new(Tools::default());
    let app = ui.app();
    app.set_cache_folder(dir.path().to_string_lossy().as_ref().into());
    app.invoke_scan();
    ui.wait_until(|app| !app.get_scanning());
    assert_eq!(app.get_status(), "No pairs found");

    app.set_cache_folder(dir.path().join("none").to_string_lossy().as_ref().into());
    app.invoke_scan();
    ui.wait_until(|app| !app.get_scanning());
    assert!(ui.log()[1].starts_with("Error: File not found: "));
}

#[test]
fn tabs_work_with_mouse_and_keyboard() {
    let ui = Ui::new(Tools::default());
    picture(800, 700);
    click(&ui.window, 400.0, 120.0);
    assert!(ui.app().get_tab() == Tab::Merge);
    // The first stop of the keyboard is the first tab.
    press(&ui.window, slint::platform::Key::Tab);
    press(&ui.window, " ");
    assert!(ui.app().get_tab() == Tab::Download);
}

#[test]
fn the_chosen_browser_is_still_shown_after_a_tab_switch() {
    let ui = Ui::new(Tools::default());
    let app = ui.app();
    app.set_use_cookies(true);
    let chrome = picture(800, 700);
    app.set_browser("firefox".into());
    app.set_tab(Tab::Merge);
    picture(800, 700);
    app.set_tab(Tab::Download);
    let firefox = picture(800, 700);
    assert!(
        chrome.as_bytes() != firefox.as_bytes(),
        "still shows Chrome"
    );
}

/// Writes pictures of the window for a person to look at:
/// `PICTURES=<folder> cargo test pictures -- --ignored`
#[test]
#[ignore]
fn pictures() {
    let folder = std::path::PathBuf::from(std::env::var_os("PICTURES").unwrap());
    let ui = Ui::new(Tools {
        ytdlp: Some("yt-dlp".into()),
        ffmpeg: None,
    });
    let app = ui.app();
    save_picture(&picture(800, 700), &folder.join("download.png"));
    app.set_tab(Tab::Merge);
    app.invoke_start();
    save_picture(&picture(800, 700), &folder.join("merge.png"));

    let cache = tempfile::tempdir().unwrap();
    for i in 0..30 {
        m4s_pair(
            &cache.path().join(i.to_string()),
            &format!(
                "Episode {i} with a long title that needs more than one line in the log below"
            ),
        );
    }
    app.set_tab(Tab::Batch);
    app.set_cache_folder(cache.path().to_string_lossy().as_ref().into());
    app.invoke_scan();
    ui.wait_until(|app| !app.get_scanning());
    app.set_processing(true);
    app.set_progress(40.0);
    save_picture(&picture(700, 600), &folder.join("batch.png"));
}
