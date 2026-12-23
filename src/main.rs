#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(test, unix))]
#[allow(dead_code)] // the library uses the rest
mod test_server;
mod ui;

fn main() -> Result<(), slint::PlatformError> {
    ui::run()
}
