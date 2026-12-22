//! The system's file dialogs behind the Browse buttons.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use rfd::{AsyncFileDialog, FileHandle};
use slint::ComponentHandle;

use super::controller::Controller;
use super::{App, MainWindow};

const VIDEO: &[&str] = &["m4s", "mp4", "mkv", "webm", "avi", "flv", "mov"];
const AUDIO: &[&str] = &["m4s", "m4a", "mp3", "aac", "ogg", "wav", "opus"];

pub fn connect(window: &MainWindow, controller: &Rc<Controller>) {
    let app = window.global::<App>();

    let weak = window.as_weak();
    app.on_browse_download_folder(move || {
        let Some(window) = weak.upgrade() else { return };
        ask(&window, dialog(&window).pick_folder(), |app, path| {
            app.set_download_folder(text(&path));
        });
    });

    let weak = window.as_weak();
    app.on_browse_cache_folder(move || {
        let Some(window) = weak.upgrade() else { return };
        ask(&window, dialog(&window).pick_folder(), |app, path| {
            app.set_cache_folder(text(&path));
        });
    });

    let weak = window.as_weak();
    app.on_browse_batch_output(move || {
        let Some(window) = weak.upgrade() else { return };
        ask(&window, dialog(&window).pick_folder(), |app, path| {
            app.set_batch_output(text(&path));
        });
    });

    let weak = window.as_weak();
    let controller = Rc::clone(controller);
    app.on_browse_video(move || {
        let Some(window) = weak.upgrade() else { return };
        let picker = dialog(&window)
            .add_filter("Video/M4S", VIDEO)
            .add_filter("All Files", &["*"]);
        let controller = Rc::clone(&controller);
        ask(&window, picker.pick_file(), move |_, path| {
            controller.video_picked(&path);
        });
    });

    let weak = window.as_weak();
    app.on_browse_audio(move || {
        let Some(window) = weak.upgrade() else { return };
        let picker = dialog(&window)
            .add_filter("Audio/M4S", AUDIO)
            .add_filter("All Files", &["*"]);
        ask(&window, picker.pick_file(), |app, path| {
            app.set_audio_path(text(&path));
        });
    });

    let weak = window.as_weak();
    app.on_browse_merge_output(move || {
        let Some(window) = weak.upgrade() else { return };
        let mut picker = dialog(&window)
            .add_filter("MP4", &["mp4"])
            .add_filter("MKV", &["mkv"])
            .add_filter("All Files", &["*"]);
        let current = PathBuf::from(window.global::<App>().get_merge_output().as_str());
        if let Some(name) = current.file_name() {
            picker = picker.set_file_name(name.to_string_lossy());
        }
        if let Some(folder) = current.parent().filter(|folder| folder.is_dir()) {
            picker = picker.set_directory(folder);
        }
        ask(&window, picker.save_file(), |app, path| {
            app.set_merge_output(text(&path));
        });
    });
}

fn dialog(window: &MainWindow) -> AsyncFileDialog {
    AsyncFileDialog::new().set_parent(&window.window().window_handle())
}

/// Wait for the dialog without blocking the window.
fn ask(
    window: &MainWindow,
    dialog: impl Future<Output = Option<FileHandle>> + 'static,
    then: impl FnOnce(App, PathBuf) + 'static,
) {
    let weak = window.as_weak();
    let waiting = slint::spawn_local(async move {
        let Some(file) = dialog.await else { return };
        if let Some(window) = weak.upgrade() {
            then(window.global::<App>(), file.path().to_path_buf());
        }
    });
    debug_assert!(waiting.is_ok(), "called from the event loop");
}

fn text(path: &Path) -> slint::SharedString {
    path.to_string_lossy().as_ref().into()
}
