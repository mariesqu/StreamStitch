//! The window and what it does.

mod controller;
mod dialogs;
#[cfg(test)]
mod headless;
#[cfg(test)]
mod tests;

slint::include_modules!();

use slint::ComponentHandle;
use streamstitch::core::tools::Tools;

use controller::Controller;

pub fn run() -> Result<(), slint::PlatformError> {
    let window = MainWindow::new()?;
    window.global::<Theme>().set_mono(MONO_FONT.into());

    let weak = window.as_weak();
    let controller = Controller::new(&window, Tools::find(), move || {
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
