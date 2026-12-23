//! The window and what it does.

mod controller;
mod dialogs;
#[cfg(test)]
mod headless;
mod item;
mod queue;
#[cfg(test)]
mod tests;
mod words;

slint::include_modules!();

use slint::ComponentHandle;
use streamstitch::core::reveal::show_file;
use streamstitch::core::tools::{updates_folder, Tools};
use streamstitch::engine::{UpdateOptions, YTDLP_RELEASES};

use controller::{Controller, Setup};

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    window.global::<Theme>().set_mono(MONO_FONT.into());

    let updates = updates_folder().map(|folder| UpdateOptions {
        releases_url: YTDLP_RELEASES.into(),
        folder,
    });
    let settings = dirs::config_dir().map(|dir| dir.join("StreamStitch").join("settings.json"));
    let setup = Setup {
        tools: Tools::find(),
        updates,
        settings_file: settings,
        show_file,
    };
    let weak = window.as_weak();
    let controller = Controller::new(&window, setup, move || {
        // Fails only once the event loop has ended, with nothing left to show.
        let _ = weak.upgrade_in_event_loop(|window| window.global::<App>().invoke_drain());
    });
    dialogs::connect(&window, &controller);

    let result = window.run();
    controller.shut_down();
    result
}

const MONO_FONT: &str = if cfg!(target_os = "macos") {
    "Menlo"
} else if cfg!(windows) {
    "Consolas"
} else {
    "DejaVu Sans Mono"
};
