//! Windows. It draws corners, edge and shadow itself.

use eframe::egui::Rect;
use winit::window::Window;

use super::Screen;
use crate::chrome::Chrome;

/// A taskbar at the usual size. Where it really is, only unsafe code can ask.
const TASKBAR: f32 = 48.0;

pub fn chrome(_is_wayland: bool) -> Chrome {
    Chrome::by_system(true)
}

pub fn current(window: &Window) -> Option<Screen> {
    let (whole, scale) = super::monitor(window, None)?;
    let mut free = whole;
    free.max.y -= TASKBAR * scale;
    Some(Screen { whole, free, scale })
}

pub fn put(window: &Window, place: Rect) {
    super::put_in_pixels(window, place);
}

pub fn pixels_per_unit(_window: &Window) -> f32 {
    1.0
}

/// Only Windows 11 has round corners.
#[cfg(windows)]
pub fn prepare(window: &Window, _shade: f32) {
    use winit::platform::windows::{Color, CornerPreference, WindowExtWindows as _};
    window.set_corner_preference(CornerPreference::Round);
    window.set_border_color(Some(Color::from_rgb(0x4a, 0x50, 0x5c)));
}

#[cfg(not(windows))]
pub fn prepare(_window: &Window, _shade: f32) {}

/// Windows gives the focus back when the window is gone.
pub fn leave() {}

/// The window itself knows it.
pub fn is_in_front(_window: &Window) -> Option<bool> {
    None
}

/// The command for the focus is enough.
pub fn raise(_window: &Window) {}
