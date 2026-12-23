//! Runs the window in a test without a display: Slint's software renderer
//! draws it into memory. From Quill.

// Some are only for tests that do not run on Windows.
#![cfg_attr(not(unix), allow(dead_code, unused_imports))]

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Clipboard, Key, Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, PhysicalSize, PlatformError};
use slint::{Rgb8Pixel, SharedPixelBuffer};

thread_local! {
    static WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) };
    static CLIPBOARD: RefCell<String> = const { RefCell::new(String::new()) };
    static NOW: Cell<Duration> = const { Cell::new(Duration::ZERO) };
}

struct Headless;

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        WINDOW.set(Some(window.clone()));
        Ok(window)
    }

    fn duration_since_start(&self) -> Duration {
        NOW.get()
    }

    fn clipboard_text(&self, _: Clipboard) -> Option<String> {
        Some(CLIPBOARD.with_borrow(String::clone))
    }
}

/// What the next paste gives. The system's clipboard is left alone.
pub fn set_clipboard(text: &str) {
    CLIPBOARD.set(text.into());
}

/// Call before creating the window. Each test has its own thread, and with it
/// its own platform.
pub fn init() {
    let _ = slint::platform::set_platform(Box::new(Headless));
}

/// Let timers and change handlers run, as the event loop does.
pub fn settle() {
    NOW.set(NOW.get() + Duration::from_millis(400));
    // A change handler may trigger the next one.
    for _ in 0..4 {
        slint::platform::update_timers_and_animations();
    }
}

pub fn press(component: &impl ComponentHandle, key: impl Into<slint::SharedString>) {
    let text = key.into();
    let window = component.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    window.dispatch_event(WindowEvent::KeyReleased { text });
    settle();
}

/// Such as Control and V.
pub fn press_with(component: &impl ComponentHandle, modifier: Key, key: &str) {
    let text: slint::SharedString = modifier.into();
    let window = component.window();
    window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    press(component, key);
    window.dispatch_event(WindowEvent::KeyReleased { text });
}

pub fn click(component: &impl ComponentHandle, x: f32, y: f32) {
    let position = LogicalPosition::new(x, y);
    let button = PointerEventButton::Left;
    let window = component.window();
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    settle();
}

/// Draw the window at this size. The app uses Skia, which may draw some
/// things differently.
pub fn picture(width: u32, height: u32) -> SharedPixelBuffer<Rgb8Pixel> {
    let window = WINDOW.with_borrow(|window| window.clone());
    let window = window.expect("the window was created on this thread");
    window.set_size(PhysicalSize::new(width, height));
    let mut buffer = SharedPixelBuffer::<Rgb8Pixel>::new(width, height);
    // The first round lays out the lists, the second scrolls them.
    for _ in 0..3 {
        window.request_redraw();
        settle();
        window.draw_if_needed(|renderer| {
            renderer.render(buffer.make_mut_slice(), width as usize);
        });
    }
    buffer
}

pub fn save_picture(image: &SharedPixelBuffer<Rgb8Pixel>, path: &std::path::Path) {
    let file = std::fs::File::create(path).unwrap();
    let mut png = png::Encoder::new(file, image.width(), image.height());
    png.set_color(png::ColorType::Rgb);
    let mut writer = png.write_header().unwrap();
    writer.write_image_data(image.as_bytes()).unwrap();
}
