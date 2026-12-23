//! Drives the window as a user does, with small scripts in place of yt-dlp
//! and ffmpeg.

// Many tests use shell scripts, so they and their helpers are for Unix only.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::platform::Key;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use streamstitch::core::cache_scanner::CachePair;
use streamstitch::core::error::AppError;
use streamstitch::core::tools::Tools;
use streamstitch::engine::{
    AudioChoice, JobEvent, LinkInfo, Place, Saved, StreamKind, UpdateOptions, VideoChoice,
};

use super::controller::{Controller, Setup};
use super::headless::{
    click, init, picture, press, press_with, save_picture, set_clipboard, settle,
};
use super::item::{Files, Folder, Item, Link, Work};
use super::queue::State;
use super::words::USUALS;
use super::{App, Grid, MainWindow, Row, Theme};
#[cfg(unix)]
use crate::test_server::{fake_ytdlp, Release, Server};

thread_local! {
    /// What the file manager was asked to show.
    static SHOWN: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

struct Ui {
    window: MainWindow,
    controller: Rc<Controller>,
    /// Where it saves, and where the scripts and the settings are.
    dir: PathBuf,
}

impl Ui {
    /// Without updates, so that nothing runs before a test asks for it.
    fn new(dir: &Path, tools: Tools) -> Self {
        Self::with_updates(dir, tools, None)
    }

    fn with_updates(dir: &Path, tools: Tools, updates: Option<UpdateOptions>) -> Self {
        init();
        let window = MainWindow::new().unwrap();
        let settings = dir.join("settings.json");
        if !settings.exists() {
            let text = format!(r#"{{"folder": {:?}}}"#, dir.to_string_lossy());
            std::fs::write(&settings, text).unwrap();
        }
        let setup = Setup {
            tools,
            updates,
            settings_file: Some(settings),
            show_file: |path| {
                path.metadata()?;
                SHOWN.with_borrow_mut(|shown| shown.push(path.into()));
                Ok(())
            },
        };
        // The tests drain the messages themselves.
        let controller = Controller::new(&window, setup, || ());
        window.show().unwrap();
        settle();
        Self {
            window,
            controller,
            dir: dir.into(),
        }
    }

    fn app(&self) -> App<'_> {
        self.window.global::<App>()
    }

    fn rows(&self) -> Vec<Row> {
        self.app().get_rows().iter().collect()
    }

    /// The row whose title ends with this.
    fn row(&self, title: &str) -> Row {
        let rows = self.rows();
        let found = rows.iter().find(|row| row.title.ends_with(title));
        found.unwrap_or_else(|| panic!("no {title}")).clone()
    }

    /// The right-hand text of each row.
    fn sides(&self) -> Vec<String> {
        self.rows().iter().map(|row| row.side.to_string()).collect()
    }

    fn save(&self, links: &str) {
        self.app().set_links(links.into());
        self.app().invoke_save();
    }

    /// Show messages until `done`, or fail after ten seconds.
    fn wait_until(&self, done: impl Fn() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "{:?} {:?}",
                self.sides(),
                self.app().get_update_text()
            );
            std::thread::sleep(Duration::from_millis(10));
            self.app().invoke_drain();
        }
    }

    fn wait_for_status(&self, status: &str) {
        self.wait_until(|| self.app().get_status() == status);
    }

    fn wait_for_update(&self, text: &str) {
        self.wait_until(|| !self.app().get_updating() && self.app().get_update_text() == text);
    }

    fn write(&self, name: &str, text: &str) {
        std::fs::write(self.dir.join(name), text).unwrap();
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.dir.join(name)).unwrap_or_default()
    }
}

fn temp() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[cfg(unix)]
fn script(folder: &Path, name: &str, body: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let path = folder.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    Some(path)
}

/// Downloads `https://a/NAME` until there is a file `go-NAME`. Fails when that
/// holds an error. With `-J` it prints the file `NAME.json`.
#[cfg(unix)]
const YTDLP: &str = r#"dir=$(dirname "$0")
printf '%s\n' "$@" > "$dir/args"
for url; do :; done
name=$(basename "$url")
if [ "$1" = -J ]; then
    while [ ! -e "$dir/$name.json" ]; do sleep 0.02; done
    grep '^ERROR' "$dir/$name.json" >&2 && exit 1
    cat "$dir/$name.json"; exit
fi
echo "$name" >> "$dir/started"
echo "[streamstitch:title] {\"title\": \"Video $name\", \"height\": 1080, \"language\": \"en\"}"
echo "message of $name"
stream() { echo "[streamstitch:stream] {\"progress\": {\"status\": \"$1\", \"downloaded_bytes\": $2, \"total_bytes\": 104857600, \"eta\": 4}, \"info\": {\"vcodec\": \"avc1\", \"acodec\": \"none\"}}"; }
stream downloading 10485760
while [ ! -e "$dir/go-$name" ]; do
    [ -e "$dir/half-$name" ] && stream downloading 52428800
    sleep 0.02
done
grep '^ERROR' "$dir/go-$name" >&2 && exit 1
home=${2#home:}
echo video > "$home/$name.mp4"
echo "[streamstitch:file] \"$home/$name.mp4\"""#;

#[cfg(unix)]
fn with_ytdlp(dir: &Path) -> Ui {
    let tools = Tools {
        ytdlp: script(dir, "yt-dlp", YTDLP),
        ffmpeg: Some("ffmpeg".into()),
    };
    Ui::new(dir, tools)
}

fn m4s_pair(folder: &Path, title: &str) {
    std::fs::create_dir_all(folder).unwrap();
    // One zero too many: a padded header.
    std::fs::write(folder.join("video.m4s"), b"\0\0\0\0\x1cftypvideo").unwrap();
    std::fs::write(folder.join("audio.m4s"), b"\0\0\0\x1cftypaudio").unwrap();
    let entry = format!(r#"{{"title":"{title}"}}"#);
    std::fs::write(folder.join("entry.json"), entry).unwrap();
}

// ── The top bar ─────────────────────────────────────────────────────────────

#[test]
fn starts_empty_and_says_what_is_missing() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    let app = ui.app();
    let folder = dir.path().file_name().unwrap().to_string_lossy();
    assert_eq!(app.get_status(), format!("Saving to {folder}").as_str());
    assert!(app.get_ytdlp_missing());
    assert!(app.get_ffmpeg_missing());
    assert_eq!(app.get_usuals().row_count(), 9);
    assert!(!app.get_updating());
}

#[test]
fn an_empty_field_is_not_silent() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    for action in [App::invoke_save, App::invoke_choose] {
        ui.app().set_links(" \n ".into());
        action(&ui.app());
        assert_eq!(ui.app().get_notice(), "Paste the link of a video first.");
        assert_eq!(ui.rows().len(), 0);
        // Until something is typed.
        picture(800, 700);
        click(&ui.window, 100.0, 34.0);
        press(&ui.window, "x");
        assert_eq!(ui.app().get_notice(), "");
    }
}

#[cfg(unix)]
#[test]
fn pasted_lines_are_as_many_links() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    picture(800, 700);
    click(&ui.window, 100.0, 34.0);
    set_clipboard("https://a/1\r\nhttps://a/2\n\n https://a/3 ");
    press_with(&ui.window, Key::Control, "v");
    press(&ui.window, Key::Return);

    assert_eq!(ui.app().get_links(), "");
    let titles: Vec<_> = ui.rows().iter().map(|row| row.title.clone()).collect();
    assert_eq!(titles, ["https://a/1", "https://a/2", "https://a/3"]);
    assert_eq!(ui.app().get_status(), "2 running, 1 waiting");
    ui.controller.shut_down();
}

#[cfg(unix)]
#[test]
fn the_join_menu_works_with_the_keyboard() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    picture(800, 700);
    click(&ui.window, 100.0, 34.0);
    // Past the select, Save and Choose.
    for _ in 0..4 {
        press(&ui.window, Key::Tab);
    }
    press(&ui.window, Key::Return);
    press(&ui.window, Key::Escape);
    assert_eq!(ui.rows().len(), 0);
    press(&ui.window, Key::Return);
    press(&ui.window, Key::Return);
    assert_eq!(
        ui.row("Join two files").reason,
        "Choose a video and an audio file first"
    );
}

// ── The queue ───────────────────────────────────────────────────────────────

#[cfg(unix)]
#[test]
fn two_run_and_the_third_waits() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.save("https://a/1 https://a/2 https://a/3");
    ui.wait_until(|| ui.read("started").lines().count() == 2);
    assert_eq!(ui.app().get_status(), "2 running, 1 waiting");
    assert_eq!(ui.sides()[2], "Waiting");
    // On top, but last.
    ui.save("https://a/4");
    assert_eq!(ui.sides()[0], "Waiting");

    ui.write("go-1", "");
    ui.wait_until(|| ui.read("started").lines().count() == 3);
    assert!(ui.read("started").ends_with("3\n"));
    for name in ["go-2", "go-3", "go-4"] {
        ui.write(name, "");
    }
    ui.wait_for_status("Nothing running");
    let done = ui.row("Video 1");
    assert_eq!(done.side, "0 KB");
    assert_eq!(done.note, "1080p, English audio, MP4");
    ui.app().invoke_act(done.id);
    assert_eq!(SHOWN.take(), [dir.path().join("1.mp4")]);
    std::fs::rename(dir.path().join("1.mp4"), dir.path().join("moved")).unwrap();
    ui.app().invoke_act(done.id);
    assert!(ui
        .app()
        .get_notice()
        .starts_with("This is not there any more: "));
    ui.app().invoke_remove(done.id);
    assert_eq!(ui.rows().len(), 3);
}

#[cfg(unix)]
#[test]
fn the_same_link_is_not_downloaded_twice_at_once() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.save("https://a/1 https://a/1");
    ui.wait_until(|| ui.read("started") == "1\n");
    assert_eq!(ui.app().get_status(), "1 running, 1 waiting");
    ui.write("go-1", "");
    ui.wait_for_status("Nothing running");
    assert_eq!(ui.read("started"), "1\n1\n");
}

#[cfg(unix)]
#[test]
fn a_failure_opens_its_row_and_stops_nothing_else() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.write("go-1", "ERROR: [site] This video is gone");
    ui.save("https://a/1 https://a/2 https://a/3");
    ui.wait_for_status("2 running, 1 needs you");
    let failed = ui.row("Video 1");
    assert!(failed.open);
    assert_eq!(failed.message, "[site] This video is gone");
    assert_eq!(failed.primary, "Try again");
    assert_eq!(failed.log_button, "Show log");
    assert!(failed.can_update && failed.browser < 0);
    assert!(!ui.row("Video 2").open);

    ui.app().invoke_toggle_log(failed.id);
    let log = ui.row("Video 1").log;
    assert!(log.contains("message of 1\n"), "{log}");
    assert!(log.contains("ERROR: [site] This video is gone"));

    // Again, with the same options, when there is room.
    ui.write("go-1", "");
    ui.app().invoke_go(failed.id);
    assert_eq!(ui.app().get_status(), "2 running, 1 waiting");
    ui.write("go-2", "");
    ui.write("go-3", "");
    ui.wait_for_status("Nothing running");
    assert!(dir.path().join("1.mp4").exists());
}

#[cfg(unix)]
#[test]
fn progress_keeps_the_open_row_and_the_keyboard() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.save("https://a/1");
    ui.wait_until(|| ui.row("1").side == "10 of 100 MB");
    picture(800, 700);
    click(&ui.window, 100.0, 34.0);
    for _ in 0..5 {
        press(&ui.window, Key::Tab);
    }
    press(&ui.window, " ");
    let row = ui.row("Video 1");
    assert!(row.open && row.grid == Grid::Threads);
    assert_eq!(row.video.end, "10%");

    ui.write("half-1", "");
    ui.wait_until(|| ui.row("1").video.end == "50%");
    // A new row on top moves this one.
    ui.save("https://a/2");
    ui.wait_until(|| ui.row("2").side == "10 of 100 MB");
    picture(800, 700);
    let row = ui.row("Video 1");
    assert!(row.open);
    assert_eq!(row.side, "4 s left");
    press(&ui.window, Key::Return);
    assert!(!ui.row("Video 1").open);
    assert!(!ui.row("Video 2").open);
    ui.controller.shut_down();
}

#[cfg(unix)]
#[test]
fn a_stopped_row_can_be_tried_again_or_removed() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.save("https://a/1 https://a/2 https://a/3");
    ui.wait_until(|| ui.read("started").lines().count() == 2);
    let id = ui.row("1").id;
    assert_eq!(ui.row("1").action, "Stop");
    ui.app().invoke_act(id);
    ui.app().invoke_act(id);
    // The next one takes its place.
    ui.wait_until(|| ui.read("started").lines().count() == 3);
    let row = ui.rows()[0].clone();
    assert_eq!(row.side, "Stopped");
    assert!(row.open);
    assert_eq!(row.primary, "Try again");
    assert_eq!(row.action, "Remove");

    ui.app().invoke_go(id);
    assert_eq!(ui.rows()[0].side, "Waiting");
    ui.app().invoke_act(id);
    assert_eq!(ui.rows().len(), 2);
    assert_eq!(ui.app().get_status(), "2 running");
    ui.controller.shut_down();
}

/// The process ids that the scripts have written.
#[cfg(unix)]
fn alive(pids: &str) -> usize {
    let pids = pids.lines().map(|pid| pid.trim().parse().unwrap());
    // SAFETY: signal 0 only asks.
    pids.filter(|pid| unsafe { libc::kill(*pid, 0) == 0 })
        .count()
}

#[cfg(unix)]
#[test]
fn closing_the_app_stops_jobs_and_lookups() {
    let dir = temp();
    let body = r#"echo $$ >> "$(dirname "$0")/pids"; sleep 60"#;
    let tools = Tools {
        ytdlp: script(dir.path(), "yt-dlp", body),
        ffmpeg: None,
    };
    let ui = Ui::new(dir.path(), tools);
    ui.save("https://a/1 https://a/2 https://a/3");
    ui.app().set_links("https://a/4".into());
    ui.app().invoke_choose();
    ui.wait_until(|| ui.read("pids").lines().count() == 3);
    assert_eq!(alive(&ui.read("pids")), 3);
    let start = Instant::now();
    ui.controller.shut_down();
    assert!(start.elapsed() < Duration::from_secs(5));
    ui.app().invoke_drain();
    assert_eq!(alive(&ui.read("pids")), 0);
    assert_eq!(ui.read("pids").lines().count(), 3, "nothing new starts");
}

#[test]
fn a_missing_tool_fails_the_row() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    ui.save("https://a/1");
    ui.wait_for_status("1 needs you");
    let row = ui.row("1");
    assert_eq!(row.message, "yt-dlp is missing. Update yt-dlp to get it.");
    assert!(row.can_update);
}

// ── Choose ──────────────────────────────────────────────────────────────────

const LOOKED_UP: &str = r#"{"title": "Lighthouse", "duration": 760, "formats": [{"format_id": "a1", "vcodec": "none", "acodec": "mp4a", "language": "en", "filesize": 11534336}, {"format_id": "v7", "height": 720, "vcodec": "avc1", "acodec": "none", "filesize": 63963136}, {"format_id": "v10", "height": 1080, "vcodec": "avc1", "acodec": "none", "filesize": 123731968}]}"#;

#[cfg(unix)]
#[test]
fn choosing_shows_what_the_site_offers_and_saves_the_choice() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.app().set_links("https://a/1".into());
    ui.app().invoke_choose();
    assert_eq!(ui.rows()[0].note, "Looking up…");
    assert_eq!(ui.app().get_status(), "1 looking up");
    ui.write("1.json", LOOKED_UP);
    ui.wait_for_status("1 to choose");
    let row = ui.row("Lighthouse");
    assert!(row.open && row.grid == Grid::Choose);
    assert_eq!(row.out, "Lighthouse 1080p en.mp4");
    assert_eq!(row.out_size, "about 129 MB");

    ui.app().invoke_choose_video(row.id, 1);
    let row = ui.row("Lighthouse");
    assert_eq!(row.out, "Lighthouse 720p en.mp4");
    let place = dir.path().join("elsewhere");
    ui.controller.set_place(row.id, place.clone());
    assert_eq!(ui.row("Lighthouse").place, "in elsewhere");
    ui.write("go-1", "ERROR: no");
    ui.app().invoke_go(row.id);
    ui.wait_for_status("1 needs you");
    let is_chosen = || {
        let args = ui.read("args");
        assert!(args.contains("\nv7+a1\n"), "{args}");
        assert!(args.contains(place.to_str().unwrap()), "{args}");
    };
    is_chosen();
    // What was chosen is not lost.
    ui.write("args", "");
    ui.write("go-1", "");
    ui.app().invoke_go(row.id);
    ui.wait_for_status("Nothing running");
    is_chosen();
}

#[cfg(unix)]
#[test]
fn a_lookup_can_sign_in_and_try_again() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.write("1.json", "ERROR: [site] Please sign in to watch");
    ui.app().set_links("https://a/1".into());
    ui.app().invoke_choose();
    ui.wait_for_status("1 needs you");
    let row = ui.rows()[0].clone();
    assert_eq!(row.note, "This video needs you to be signed in");
    assert_eq!(row.browser, 1);
    assert!(!ui.read("args").contains("--cookies-from-browser"));

    // Still shown when the row is rebuilt.
    let firefox = picture(800, 700);
    ui.app().invoke_set_row_browser(row.id, 2);
    ui.app().invoke_toggle(row.id);
    picture(800, 700);
    ui.app().invoke_toggle(row.id);
    assert_eq!(ui.rows()[0].browser, 2);
    let chrome = picture(800, 700);
    assert!(chrome.as_bytes() != firefox.as_bytes(), "still Firefox");

    ui.write("1.json", LOOKED_UP);
    ui.app().invoke_go(row.id);
    ui.wait_for_status("1 to choose");
    assert!(ui.read("args").contains("--cookies-from-browser\nchrome\n"));
}

#[cfg(unix)]
#[test]
fn another_browser_can_be_tried_after_a_missing_one() {
    let dir = temp();
    let body = r#"case "$*" in
*"--cookies-from-browser firefox"*) echo "ERROR: could not find firefox cookies database in '/x'" >&2; exit 1;;
*"--cookies-from-browser"*) echo "ERROR: gone" >&2; exit 1;;
*) echo "ERROR: [site] Please sign in to watch" >&2; exit 1;; esac"#;
    let ytdlp = script(dir.path(), "yt-dlp", body);
    let ui = Ui::new(
        dir.path(),
        Tools {
            ytdlp,
            ffmpeg: None,
        },
    );
    ui.save("https://a/1");
    ui.wait_for_status("1 needs you");
    let id = ui.rows()[0].id;
    ui.app().invoke_go(id);
    ui.wait_until(|| ui.rows()[0].message.contains("could not be read"));
    assert_eq!(ui.rows()[0].browser, 1);
    // Another one, then none.
    ui.app().invoke_set_row_browser(id, 2);
    ui.app().invoke_go(id);
    ui.wait_until(|| ui.rows()[0].message == "gone");
    ui.app().invoke_set_row_browser(id, 0);
    assert_eq!(ui.rows()[0].browser, 0);
    ui.app().invoke_go(id);
    ui.wait_until(|| ui.rows()[0].note.contains("signed in"));
}

#[cfg(unix)]
#[test]
fn another_folder_can_be_tried_after_one_that_refuses() {
    use std::os::unix::fs::PermissionsExt;
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    let locked = dir.path().join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();
    ui.controller.set_folder(locked);
    ui.save("https://a/1");
    ui.wait_for_status("1 needs you");
    let row = ui.rows()[0].clone();
    assert!(row.message.starts_with("The system said:"));
    assert_eq!(row.place, "in locked");
    ui.controller.set_place(row.id, dir.path().join("open"));
    ui.write("go-1", "");
    ui.app().invoke_go(row.id);
    ui.wait_for_status("Nothing running");
}

#[cfg(unix)]
#[test]
fn a_stop_as_a_lookup_ends_does_not_choose_for_the_person() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.write("1.json", LOOKED_UP);
    ui.app().set_links("https://a/1".into());
    ui.app().invoke_choose();
    // It ends, and the window has not shown it yet.
    std::thread::sleep(Duration::from_millis(1500));
    let id = ui.rows()[0].id;
    ui.app().invoke_act(id);
    ui.app().invoke_drain();
    assert_eq!(ui.rows()[0].side, "Stopped");
    ui.app().invoke_go(id);
    assert_eq!(ui.app().get_status(), "1 looking up");
    ui.wait_for_status("1 to choose");
}

#[cfg(unix)]
#[test]
fn a_double_click_removes_one_row() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    ui.save("https://a/1 https://a/2 https://a/3 https://a/4");
    // Both on the button of the third row, which moves away.
    ui.app().invoke_act(ui.rows()[2].id);
    ui.app().invoke_act(ui.rows()[2].id);
    assert_eq!(ui.rows().len(), 3);
    std::thread::sleep(Duration::from_millis(450));
    ui.app().invoke_act(ui.rows()[2].id);
    assert_eq!(ui.rows().len(), 2);
    ui.controller.shut_down();
}

// ── Joining ─────────────────────────────────────────────────────────────────

/// The output is the last argument.
#[cfg(unix)]
const FFMPEG: &str = r#"for out; do :; done
case "$out" in *broken*) echo "no such codec" >&2; exit 1;; esac
head -c 2097152 /dev/zero > "$out""#;

#[cfg(unix)]
fn with_ffmpeg(dir: &Path) -> Ui {
    let tools = Tools {
        ytdlp: None,
        ffmpeg: script(dir, "ffmpeg", FFMPEG),
    };
    Ui::new(dir, tools)
}

#[cfg(unix)]
#[test]
fn joins_two_files() {
    let dir = temp();
    m4s_pair(dir.path(), "one");
    let ui = with_ffmpeg(dir.path());
    ui.app().invoke_join_files();
    let row = ui.row("Join two files");
    let id = row.id;
    assert!(row.open && !row.primary_on);
    assert_eq!(ui.app().get_status(), "Nothing running");
    // Does nothing yet.
    ui.app().invoke_go(id);

    ui.controller.set_video(id, dir.path().join("video.m4s"));
    let row = ui.row("Join two files");
    assert_eq!(row.out, "video_merged.mp4, next to the video");
    assert_eq!(row.reason, "Choose an audio file first");
    ui.controller.set_audio(id, dir.path().join("audio.m4s"));
    let repaired = "video.m4s, header will be repaired in a copy";
    ui.wait_until(|| ui.rows()[0].video.text == repaired);
    let row = ui.row("Join two files");
    assert_eq!(row.audio.text, "audio.m4s");
    assert!(row.primary_on && row.reason.is_empty());

    // It fails, and can be changed.
    ui.controller.set_output(id, &dir.path().join("broken.mp4"));
    ui.app().invoke_go(id);
    ui.wait_for_status("1 needs you");
    let row = ui.row("video + audio");
    assert_eq!(row.message, "FFmpeg could not join them: no such codec");
    assert!(row.editable && !row.can_update);
    ui.controller.set_output(id, &dir.path().join("mine.mp4"));
    ui.app().invoke_go(id);
    ui.wait_for_status("Nothing running");
    let row = ui.row("video + audio");
    assert_eq!(row.note, "Joined from two files");
    assert_eq!(row.side, "2.0 MB, header repaired");
    assert!(dir.path().join("mine.mp4").exists());
}

#[cfg(unix)]
#[test]
fn a_join_never_replaces_the_file_of_another() {
    let dir = temp();
    m4s_pair(dir.path(), "one");
    std::fs::write(dir.path().join("video_merged.mp4"), "from before").unwrap();
    let ui = with_ffmpeg(dir.path());
    // The same video twice, both added before either is joined.
    let ids = [0, 1].map(|_| {
        ui.app().invoke_join_files();
        let id = ui.rows()[0].id;
        ui.controller.set_video(id, dir.path().join("video.m4s"));
        ui.controller.set_audio(id, dir.path().join("audio.m4s"));
        id
    });
    for id in ids {
        ui.app().invoke_go(id);
    }
    // The answer of a dialog that was still open.
    ui.controller
        .set_output(ids[0], &dir.path().join("late.mp4"));
    ui.wait_for_status("Nothing running");

    assert_eq!(ui.read("video_merged.mp4"), "from before");
    for (id, name) in ids
        .iter()
        .zip(["video_merged (2).mp4", "video_merged (3).mp4"])
    {
        let row = ui.rows().into_iter().find(|row| row.id == *id).unwrap();
        let path = dir.path().join(name);
        assert!(path.exists());
        assert!(row.message.starts_with(&*path.to_string_lossy()));
    }
}

#[cfg(unix)]
#[test]
fn joins_a_folder() {
    let dir = temp();
    let cache = dir.path().join("bilibili/download");
    m4s_pair(&cache.join("1"), "good");
    m4s_pair(&cache.join("2"), "broken");
    let ui = with_ffmpeg(dir.path());
    ui.controller.add_folder(cache.clone());
    ui.wait_until(|| ui.rows()[0].primary == "Join 2 videos");
    let row = ui.row("bilibili/download");
    assert_eq!(row.note, "Saves in merged_output, next to the originals");
    assert_eq!(row.place, "in merged_output");
    assert!(row.open);

    ui.app().invoke_go(row.id);
    ui.wait_for_status("1 needs you");
    let row = ui.row("bilibili/download");
    assert_eq!(row.side, "1 of 2 joined");
    let pairs: Vec<_> = row.pairs.iter().collect();
    let good = pairs.iter().position(|pair| pair.title == "good").unwrap();
    assert_eq!(pairs[good].side, "2.0 MB, header repaired");
    assert!(pairs[1 - good].note.ends_with("no such codec"));
    ui.app().invoke_show_pair(row.id, 1 - good as i32);
    ui.app().invoke_show_pair(row.id, good as i32);
    assert_eq!(SHOWN.take(), [cache.join("merged_output/good.mp4")]);

    // Only the one that failed is tried again.
    ui.app().invoke_go(row.id);
    ui.wait_for_status("1 needs you");
    let row = ui.row("bilibili/download");
    assert_eq!(row.side, "1 of 2 joined");
    assert!(row.message.starts_with("1 of 2 could not"));
    assert!(!cache.join("merged_output/good (2).mp4").exists());
}

#[test]
fn a_folder_without_videos_says_so() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    ui.controller.add_folder(dir.path().into());
    ui.wait_for_status("1 needs you");
    assert!(ui.rows()[0]
        .message
        .starts_with("No video.m4s with an audio.m4s"));
    ui.controller.add_folder(dir.path().join("gone"));
    ui.wait_for_status("2 need you");
    assert!(ui.rows()[0]
        .message
        .starts_with("This is not there any more: "));
}

// ── The settings ────────────────────────────────────────────────────────────

#[cfg(unix)]
#[test]
fn the_settings_are_kept_and_used() {
    let dir = temp();
    let ui = with_ytdlp(dir.path());
    let folder = dir.path().join("videos");
    ui.app().invoke_set_usual(5);
    ui.app().invoke_set_browser(3);
    ui.controller.set_folder(folder.clone());
    drop(ui);

    let ui = with_ytdlp(dir.path());
    assert_eq!(ui.app().get_usual(), 5);
    assert_eq!(ui.app().get_browser(), 3);
    assert_eq!(ui.app().get_folder(), folder.to_str().unwrap());
    assert_eq!(ui.app().get_status(), "Saving to videos");
    ui.write("go-1", "");
    ui.save("https://a/1");
    ui.wait_for_status("Nothing running");
    let args = ui.read("args");
    assert!(args.contains("--cookies-from-browser\nedge\n"), "{args}");
    assert!(args.contains("[height<=1080]") && args.contains("\nmkv\n"));
    assert!(args.contains(folder.to_str().unwrap()));
    ui.app().invoke_set_browser(0);
    ui.save("https://a/1");
    ui.wait_for_status("Nothing running");
    assert!(!ui.read("args").contains("--cookies-from-browser"));
}

#[test]
fn escape_closes_the_settings() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    picture(800, 700);
    click(&ui.window, 758.0, 680.0);
    assert!(ui.app().get_settings_open());
    picture(800, 700);
    press(&ui.window, Key::Escape);
    assert!(!ui.app().get_settings_open());
    // The keyboard is back on the button.
    press(&ui.window, " ");
    assert!(ui.app().get_settings_open());
    picture(800, 700);
    // To the first control, past which Escape works too.
    press(&ui.window, Key::Tab);
    press(&ui.window, Key::Escape);
    assert!(!ui.app().get_settings_open());
}

// ── The list ────────────────────────────────────────────────────────────────

#[test]
fn the_list_follows_the_keyboard() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    for _ in 0..12 {
        ui.app().invoke_join_files();
    }
    picture(700, 600);
    assert!(ui.window.get_list_range() > 0.0);
    assert_eq!(ui.window.get_list_position(), 0.0);
    click(&ui.window, 100.0, 34.0);
    for _ in 0..30 {
        press(&ui.window, Key::Tab);
    }
    picture(700, 600);
    assert!(ui.window.get_list_position() > 0.0);
    // A new row is in view.
    ui.app().invoke_join_files();
    picture(700, 600);
    assert_eq!(ui.window.get_list_position(), 0.0);
}

// ── The yt-dlp update ───────────────────────────────────────────────────────

/// An app whose bundled yt-dlp is 2026.1.1, and its folder for updates.
#[cfg(unix)]
fn updatable(dir: &Path, server: &Server) -> (Ui, PathBuf) {
    let body = format!(
        r#"if [ "$1" = --version ]; then echo 2026.01.01; exit; fi
{YTDLP}"#
    );
    let folder = dir.join("updates");
    let tools = Tools {
        ytdlp: script(dir, "yt-dlp", &body),
        ffmpeg: None,
    };
    let updates = UpdateOptions {
        releases_url: server.url.clone(),
        folder: folder.clone(),
    };
    (Ui::with_updates(dir, tools, Some(updates)), folder)
}

/// The middle of "Update" in a window of 800 by 700.
#[cfg(unix)]
const UPDATE_BUTTON: (f32, f32) = (694.0, 680.0);

#[cfg(unix)]
#[test]
fn the_button_updates_ytdlp() {
    let dir = temp();
    let server = Server::start(Release::new("2026.12.12"));
    let (ui, folder) = updatable(dir.path(), &server);
    let app = ui.app();

    // The check at the start blocks nothing.
    assert_eq!(app.get_ytdlp(), "");
    assert!(!app.get_ytdlp_missing() && !app.get_updating());
    ui.wait_until(|| ui.app().get_ytdlp() == "2026.01.01");
    assert_eq!(app.get_update_text(), "");
    assert_eq!(server.requests(), [""; 0]);

    picture(800, 700);
    let (x, y) = UPDATE_BUTTON;
    click(&ui.window, x, y);
    assert!(app.get_updating());
    assert_eq!(app.get_update_text(), "Updating yt-dlp…");
    ui.wait_for_update("yt-dlp updated to 2026.12.12");
    assert_eq!(app.get_ytdlp(), "2026.12.12");
    assert!(!app.get_update_failed());

    // The next job uses it.
    ui.save("https://a/1");
    ui.wait_for_status("1 needs you");
    assert!(folder.join("yt-dlp.args").exists());
    assert_eq!(ui.read("args"), "");

    app.invoke_update_ytdlp();
    ui.wait_for_update("yt-dlp is up to date (2026.12.12)");
    app.invoke_close_update();
    assert_eq!(app.get_update_text(), "");
}

#[cfg(unix)]
#[test]
fn an_update_waits_for_the_jobs_and_holds_the_next() {
    let dir = temp();
    let server = Server::start(Release::new("2026.12.12"));
    let (ui, _) = updatable(dir.path(), &server);
    ui.save("https://a/1 https://a/2 https://a/3");
    ui.wait_until(|| ui.read("started").lines().count() == 2);
    ui.app().invoke_update_ytdlp();
    let waits = "The yt-dlp update starts when nothing runs any more.";
    assert_eq!(ui.app().get_update_text(), waits);
    assert!(ui.app().get_updating());

    // Not any more.
    ui.app().invoke_stop_update();
    assert!(!ui.app().get_updating());
    assert_eq!(ui.app().get_update_text(), "");

    ui.app().invoke_update_ytdlp();
    ui.write("go-1", "");
    ui.wait_for_status("1 running, 1 waiting");
    assert_eq!(server.requests(), [""; 0]);
    ui.write("go-2", "");
    ui.wait_for_update("yt-dlp updated to 2026.12.12");
    // Only now the third one starts, with the new yt-dlp.
    assert_eq!(ui.read("started").lines().count(), 2);
    ui.wait_for_status("1 needs you");
}

#[cfg(unix)]
#[test]
fn an_earlier_update_is_used_after_a_restart() {
    let dir = temp();
    let updates = dir.path().join("updates");
    std::fs::create_dir(&updates).unwrap();
    script(&updates, "yt-dlp", &fake_ytdlp("2026.02.02"));
    let server = Server::start(Release::new("2026.12.12"));
    let (ui, _) = updatable(dir.path(), &server);
    ui.wait_until(|| ui.app().get_ytdlp() == "2026.02.02");

    ui.save("https://a/1");
    ui.wait_for_status("1 needs you");
    assert!(updates.join("yt-dlp.args").exists());
}

/// The check at the start may be slower than an update.
#[cfg(unix)]
#[test]
fn a_late_check_does_not_undo_an_update() {
    let dir = temp();
    let updates = dir.path().join("updates");
    std::fs::create_dir(&updates).unwrap();
    // Only the first one to ask has to wait.
    let old = r#"if mkdir "$0.asked" 2>/dev/null; then
            while [ ! -e "$0.go" ]; do sleep 0.05; done
        fi
        echo 2026.02.02"#;
    script(&updates, "yt-dlp", old);
    let server = Server::start(Release::new("2026.12.12"));
    let (ui, _) = updatable(dir.path(), &server);
    ui.wait_until(|| updates.join("yt-dlp.asked").exists());

    ui.app().invoke_update_ytdlp();
    ui.wait_for_update("yt-dlp updated to 2026.12.12");
    std::fs::write(updates.join("yt-dlp.go"), "").unwrap();
    let start = Instant::now();
    ui.wait_until(|| start.elapsed() > Duration::from_millis(1500));
    assert_eq!(ui.app().get_ytdlp(), "2026.12.12");
}

#[cfg(unix)]
#[test]
fn a_failed_or_stopped_update_is_shown() {
    let dir = temp();
    let mut release = Release::new("2026.12.12");
    release.broken = Some("/latest");
    let server = Server::start(release);
    let (ui, _) = updatable(dir.path(), &server);
    ui.app().invoke_update_ytdlp();
    ui.wait_until(|| !ui.app().get_updating());
    let text = ui.app().get_update_text();
    assert!(text.starts_with("yt-dlp was not updated. Could not get http://"));
    assert!(ui.app().get_update_failed());

    let mut release = Release::new("2026.12.12");
    release.stall = true;
    let server = Server::start(release);
    let (ui, folder) = updatable(dir.path(), &server);
    ui.app().invoke_update_ytdlp();
    ui.wait_until(|| ui.app().get_update_text().ends_with('%'));
    ui.app().invoke_stop_update();
    ui.wait_for_update("The yt-dlp update was stopped.");
    assert_eq!(ui.app().get_ytdlp(), "2026.01.01");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
}

#[cfg(unix)]
#[test]
fn closing_the_app_stops_the_version_check() {
    let dir = temp();
    let body = r#"echo $$ >> "$(dirname "$0")/pids"; sleep 60"#;
    let tools = Tools {
        ytdlp: script(dir.path(), "yt-dlp", body),
        ffmpeg: None,
    };
    let updates = UpdateOptions {
        releases_url: String::new(),
        folder: dir.path().join("updates"),
    };
    let ui = Ui::with_updates(dir.path(), tools, Some(updates));
    ui.wait_until(|| ui.read("pids").ends_with('\n'));
    let start = Instant::now();
    ui.controller.shut_down();
    assert!(start.elapsed() < Duration::from_secs(5));
    assert_eq!(alive(&ui.read("pids")), 0);
}

#[test]
fn an_update_needs_a_folder() {
    let dir = temp();
    let ui = Ui::new(dir.path(), Tools::default());
    ui.app().invoke_update_ytdlp();
    let text = "This system has no folder for application data.";
    assert_eq!(ui.app().get_update_text(), text);
    assert!(ui.app().get_update_failed() && !ui.app().get_updating());
}

// ── Pictures ────────────────────────────────────────────────────────────────

const LONG: &str = "Everything you ever wanted to know about restoring a wooden boat, part 12: the keel, the ribs and the planking";

fn link_item(title: &str, usual: usize, open: bool) -> Item {
    let folder = PathBuf::from("/Users/me/Downloads");
    let link = Link::new(
        "https://example.com/v",
        folder,
        &USUALS[usual],
        None,
        false,
        Place::default(),
    );
    let mut item = Item::new(Work::Link(Box::new(link)), open);
    item.read(JobEvent::Title {
        title: title.into(),
        height: [None, Some(1080), Some(720)][usual % 4 % 3],
        language: None,
    });
    item
}

fn stream(kind: StreamKind, received: u64, total: Option<u64>) -> JobEvent {
    JobEvent::Stream {
        kind,
        received: received << 20,
        total: total.map(|mb| mb << 20),
        eta: Some(4),
        done: total == Some(received),
    }
}

fn saved(mut item: Item, path: &str, mb: u64) -> (Item, State) {
    item.saved = Some(Saved {
        path: path.into(),
        size: mb << 20,
        files: 1,
        already_there: false,
        repaired: false,
    });
    (item, State::Done)
}

fn paper_map() -> (Item, State) {
    let item = link_item("How a paper map is folded", 1, false);
    saved(
        item,
        "/Users/me/Downloads/How a paper map is folded.mp4",
        84,
    )
}

fn waiting() -> (Item, State) {
    let item = link_item("Field recording: rain on a tin roof", 8, false);
    (item, State::Waiting)
}

fn lighthouse(open: bool) -> Item {
    let mut item = link_item("", 0, open);
    item.read(JobEvent::Title {
        title: "Lighthouse at dusk, drone footage".into(),
        height: Some(1080),
        language: Some("en".into()),
    });
    item
}

fn workshop(open: bool, received: u64, total: Option<u64>) -> (Item, State) {
    let mut item = link_item("Workshop tour: letterpress", 2, open);
    item.read(stream(StreamKind::Video, received, total));
    (item, State::Running)
}

fn choices(title: &str, many: bool) -> (Item, State) {
    let mut folder = PathBuf::from("/Users/me/Downloads");
    if many {
        folder.push(LONG.repeat(2));
    }
    let mut link = Link::new(
        "https://example.com/v",
        folder,
        &USUALS[1],
        None,
        true,
        Place::default(),
    );
    let video = |height, mb: u64| VideoChoice {
        id: String::new(),
        height: Some(height),
        size: Some(mb << 20),
        has_audio: false,
        extension: None,
    };
    let audio = |language: &str| AudioChoice {
        id: String::new(),
        language: Some(language.into()),
        size: Some(11 << 20),
    };
    let mut info = LinkInfo {
        title: title.into(),
        duration: Some(760.0),
        videos: vec![video(2160, 1434), video(1080, 118), video(720, 61)],
        audios: vec![audio("en"), audio("es")],
    };
    if many {
        info.videos
            .extend([480, 360, 240, 144].map(|height| video(height, 20)));
        let more = ["fr", "de", "pt-BR", "ja", "zh-Hans", "hi", "it", "ko"];
        info.audios.extend(more.map(audio));
    }
    link.offer(info);
    (Item::new(Work::Link(Box::new(link)), true), State::ToChoose)
}

fn sign_in(title: &str) -> (Item, State) {
    let mut item = link_item(title, 1, true);
    item.fail(&AppError::SignInNeeded);
    item.read(JobEvent::Log(
        "Downloading from: https://example.com/v".into(),
    ));
    (item, State::Failed)
}

fn two_files(folder: &str) -> (Item, State) {
    let mut files = Files::default();
    let video = Path::new(folder).join("video.m4s");
    files.set_video(&video, |_| false);
    files.set_audio(&Path::new(folder).join("audio.m4s"));
    files.needs_repair(&video);
    (Item::new(Work::Files(files), true), State::ToChoose)
}

fn cache(state: State, count: usize) -> (Item, State) {
    let mut folder = Folder::new("/Users/me/bilibili/download".into());
    let titles = ["第1集 和面", "第2集 拉面", "第3集 汤底", "第4集 摆盘"];
    let pair = |title: &&str| CachePair {
        video_path: "video.m4s".into(),
        audio_path: "audio.m4s".into(),
        title: format!("厨房小课堂 {title}"),
    };
    folder.set_pairs(titles.iter().cycle().take(count).map(pair).collect());
    let mut item = Item::new(Work::Folder(folder), true);
    if state != State::ToChoose {
        for (index, repaired) in [false, true].into_iter().enumerate() {
            let result = Ok(Saved {
                path: "x.mp4".into(),
                size: (31 - 3 * index as u64) << 20,
                files: 1,
                already_there: false,
                repaired,
            });
            item.read(JobEvent::PairFinished { index, result });
        }
        item.read(JobEvent::PairStarted { index: 2 });
    }
    if state == State::Failed {
        let reason = "FFmpeg could not join them: moov atom not found";
        for index in 2..count {
            let result = Err(reason.into());
            item.read(JobEvent::PairFinished { index, result });
        }
        item.fail(&AppError::Other(
            "2 of 4 could not be joined. The reason is below.".into(),
        ));
    }
    (item, state)
}

fn with_log(mut item: Item) -> Item {
    for i in 0..60 {
        let line = format!("[download] Destination: /Users/me/Downloads/part {i}.f137.mp4");
        item.read(JobEvent::Log(line));
    }
    item.log_shown = true;
    item
}

/// Its name, the status line, and the rows.
type Scene = (&'static str, &'static str, Vec<(Item, State)>);

/// Each scene of the board, and others that could go wrong.
fn scenes() -> Vec<Scene> {
    let mut working = lighthouse(true);
    working.read(stream(StreamKind::Video, 73, Some(118)));
    working.read(stream(StreamKind::Audio, 11, Some(11)));
    working.read(JobEvent::Log("Downloading".into()));

    let mut joining = lighthouse(false);
    joining.read(stream(StreamKind::Video, 118, Some(118)));
    joining.read(stream(StreamKind::Audio, 11, Some(11)));
    joining.read(JobEvent::Joining);
    let mut joining_open = lighthouse(true);
    joining_open.read(stream(StreamKind::Video, 118, Some(118)));
    joining_open.read(stream(StreamKind::Audio, 11, Some(11)));
    joining_open.read(JobEvent::Joining);

    let mut interview = Files::default();
    interview.set_video(Path::new("/x/interview_cam.mp4"), |_| false);
    interview.set_audio(Path::new("/x/interview_mic.wav"));
    let interview = Item::new(Work::Files(interview), false);

    let mut one_file = link_item("One file that has the two", 2, true);
    one_file.read(stream(StreamKind::Both, 12, Some(61)));

    let mut failed = link_item(LONG, 0, true);
    failed.fail(&AppError::Other(
        "[generic] Unable to download webpage: HTTP Error 404: Not Found (caused by <HTTPError 404: Not Found>)"
            .into(),
    ));
    let long_path = format!("/Users/me/Movies/{}/{LONG}.mp4", "unbroken".repeat(30));
    let mut there = saved(link_item(LONG, 1, true), &long_path, 84);
    there.0.saved.as_mut().unwrap().already_there = true;

    vec![
        (
            "1-working",
            "2 running, 1 waiting",
            vec![
                (working, State::Running),
                workshop(false, 18, Some(96)),
                waiting(),
                paper_map(),
            ],
        ),
        (
            "2-choose",
            "1 running, 1 waiting, 1 to choose",
            vec![
                choices("Lighthouse at dusk, drone footage", false),
                workshop(false, 41, Some(96)),
                waiting(),
            ],
        ),
        (
            "3-needs-you",
            "1 running, 1 waiting, 1 needs you",
            vec![
                sign_in("Members’ evening: restoring a 1960s radio"),
                (joining, State::Running),
                waiting(),
                paper_map(),
            ],
        ),
        (
            "4-join",
            "Nothing running",
            vec![
                two_files("/x"),
                paper_map(),
                saved(interview, "/x/i.mp4", 212),
            ],
        ),
        (
            "5-folder",
            "1 running",
            vec![cache(State::Running, 4), paper_map()],
        ),
        ("6-empty", "Saving to Downloads", vec![]),
        (
            "7-join-not-ready",
            "Nothing running",
            vec![
                (
                    Item::new(Work::Files(Files::default()), true),
                    State::ToChoose,
                ),
                cache(State::ToChoose, 4),
            ],
        ),
        (
            "8-unknown-size",
            "2 running",
            vec![
                workshop(true, 18, None),
                workshop(false, 18, None),
                (one_file, State::Running),
                (joining_open, State::Running),
            ],
        ),
        (
            "9-long",
            "1 needs you",
            vec![(failed, State::Failed), choices(LONG, true)],
        ),
        (
            "10-done",
            "1 needs you",
            vec![there, cache(State::Failed, 4), sign_in(LONG)],
        ),
        (
            "11-log",
            "Nothing running",
            vec![
                {
                    let (item, state) = saved(lighthouse(true), "/x/Lighthouse.mp4", 129);
                    (with_log(item), state)
                },
                (link_item(LONG, 1, true), State::Stopped),
                paper_map(),
            ],
        ),
    ]
}

/// Writes pictures of the window for a person to look at:
/// `PICTURES=<folder> cargo test pictures -- --ignored`
#[test]
#[ignore]
fn pictures() {
    let folder = PathBuf::from(std::env::var_os("PICTURES").unwrap());
    let dir = temp();
    let tools = Tools {
        ytdlp: Some("yt-dlp".into()),
        ffmpeg: Some("ffmpeg".into()),
    };
    let ui = Ui::new(dir.path(), tools);
    let app = ui.app();
    let shoot = |name: &str| {
        for (theme, dark) in [("dark", true), ("light", false)] {
            ui.window.global::<Theme>().set_dark(dark);
            for (width, height) in [(800, 700), (700, 600)] {
                let file = format!("{name}-{theme}-{width}.png");
                save_picture(&picture(width, height), &folder.join(file));
            }
        }
    };

    app.set_ytdlp("2026.12.12".into());
    app.set_folder("/Users/me/Downloads".into());
    for (name, status, items) in scenes() {
        let looks = items.into_iter().zip(1..);
        let rows: VecModel<Row> = looks
            .map(|((mut item, state), id)| item.look(id, state))
            .collect();
        app.set_rows(ModelRc::new(rows));
        app.set_status(status.into());
        shoot(name);
    }

    app.set_settings_open(true);
    shoot("12-settings");
    app.set_folder(format!("/Users/me/{}/{}", LONG, "unbroken".repeat(20)).into());
    app.set_browser(1);
    app.set_notice(format!("This is not there any more: {}", "unbroken".repeat(20)).into());
    app.set_update_text(format!("Could not get {}", "unbroken".repeat(20)).into());
    shoot("16-settings-long");
    app.set_settings_open(false);

    let (_, _, mut items) = scenes().remove(0);
    let rows: Vec<Row> = (items.iter_mut().zip(1..))
        .map(|((item, state), id)| item.look(id, *state))
        .collect();
    app.set_rows(ModelRc::new(VecModel::from(rows)));
    app.set_ytdlp_missing(true);
    app.set_ffmpeg_missing(true);
    app.set_notice("Paste the link of a video first.".into());
    app.set_update_text("yt-dlp was not updated. Could not get https://github.com/yt-dlp/yt-dlp/releases/latest: io: failed to lookup address information: nodename nor servname provided, or not known".into());
    app.set_update_failed(true);
    // On the first row, with the keyboard.
    picture(800, 700);
    click(&ui.window, 100.0, 34.0);
    for _ in 0..5 {
        press(&ui.window, Key::Tab);
    }
    shoot("13-trouble");
    app.set_update_text("Downloading yt-dlp: 45%".into());
    app.set_update_failed(false);
    app.set_updating(true);
    ui.window.global::<Theme>().set_dark(true);
    picture(800, 700);
    click(&ui.window, 480.0, 34.0);
    press(&ui.window, Key::DownArrow);
    save_picture(&picture(800, 700), &folder.join("14-select.png"));
    press(&ui.window, Key::Escape);
    click(&ui.window, 745.0, 34.0);
    save_picture(&picture(800, 700), &folder.join("15-menu.png"));
}
