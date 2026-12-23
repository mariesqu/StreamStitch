//! The system's file dialogs.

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
    // The number is the row that asks.
    let on = |action: fn(&MainWindow, &Rc<Controller>, i32)| {
        let (weak, controller) = (window.as_weak(), Rc::clone(controller));
        move |id| {
            if let Some(window) = weak.upgrade() {
                action(&window, &controller, id);
            }
        }
    };

    let join_folder = on(|window, controller, _| {
        ask(controller, dialog(window).pick_folder(), |c, path| {
            c.add_folder(path);
        });
    });
    app.on_join_folder(move || join_folder(0));

    let change_folder = on(|window, controller, _| {
        let picker = in_folder(dialog(window), &controller.folder());
        ask(controller, picker.pick_folder(), |c, path| {
            c.set_folder(path);
        });
    });
    app.on_change_folder(move || change_folder(0));

    app.on_change_place(on(|window, controller, id| {
        let mut picker = dialog(window);
        if let Some(folder) = controller.output(id) {
            picker = in_folder(picker, &folder);
        }
        ask(controller, picker.pick_folder(), move |c, path| {
            c.set_place(id, path);
        });
    }));

    app.on_change_video(on(|window, controller, id| {
        let picker = dialog(window)
            .add_filter("Video/M4S", VIDEO)
            .add_filter("All Files", &["*"]);
        ask(controller, picker.pick_file(), move |c, path| {
            c.set_video(id, path);
        });
    }));

    app.on_change_audio(on(|window, controller, id| {
        let picker = dialog(window)
            .add_filter("Audio/M4S", AUDIO)
            .add_filter("All Files", &["*"]);
        ask(controller, picker.pick_file(), move |c, path| {
            c.set_audio(id, path);
        });
    }));

    app.on_change_output(on(|window, controller, id| {
        let mut picker = dialog(window)
            .add_filter("MP4", &["mp4"])
            .add_filter("MKV", &["mkv"])
            .add_filter("All Files", &["*"]);
        if let Some(current) = controller.output(id) {
            if let Some(name) = current.file_name() {
                picker = picker.set_file_name(name.to_string_lossy());
            }
            if let Some(folder) = current.parent() {
                picker = in_folder(picker, folder);
            }
        }
        ask(controller, picker.save_file(), move |c, path| {
            c.set_output(id, &path);
        });
    }));
}

fn dialog(window: &MainWindow) -> AsyncFileDialog {
    AsyncFileDialog::new().set_parent(&window.window().window_handle())
}

fn in_folder(dialog: AsyncFileDialog, folder: &Path) -> AsyncFileDialog {
    if folder.is_dir() {
        dialog.set_directory(folder)
    } else {
        dialog
    }
}

/// Wait for the dialog without blocking the window.
fn ask(
    controller: &Rc<Controller>,
    dialog: impl Future<Output = Option<FileHandle>> + 'static,
    then: impl FnOnce(&Controller, PathBuf) + 'static,
) {
    let weak = Rc::downgrade(controller);
    let waiting = slint::spawn_local(async move {
        let Some(file) = dialog.await else { return };
        if let Some(controller) = weak.upgrade() {
            then(&controller, file.path().to_path_buf());
        }
    });
    debug_assert!(waiting.is_ok(), "called from the event loop");
}
