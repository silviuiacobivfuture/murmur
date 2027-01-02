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

/// For cards: the main screen, or the one that the Human works on.
pub fn screen_for(window: &Window, is_main: bool) -> Option<Screen> {
    let (whole, scale) = match is_main {
        true => super::main_one(window)?,
        false => super::monitor(window, pointer())?,
    };
    let mut free = whole;
    free.max.y -= TASKBAR * scale;
    Some(Screen { whole, free, scale })
}

#[cfg(windows)]
fn pointer() -> Option<eframe::egui::Pos2> {
    let at = winsafe::GetCursorPos().ok()?;
    Some(eframe::egui::pos2(at.x as f32, at.y as f32))
}

#[cfg(not(windows))]
fn pointer() -> Option<eframe::egui::Pos2> {
    None
}

/// Whether the window in front fills a whole screen, as a film or a game does.
#[cfg(windows)]
pub fn is_filled(window: &Window) -> bool {
    let Some(front) = winsafe::HWND::GetForegroundWindow() else {
        return false;
    };
    // The desktop itself is as large as the screen.
    let is_desktop = |name: String| matches!(name.as_str(), "Progman" | "WorkerW");
    let Ok(place) = front.GetWindowRect() else {
        return false;
    };
    let covers = |monitor: winit::monitor::MonitorHandle| {
        let (corner, size) = (monitor.position(), monitor.size());
        place.left <= corner.x
            && place.top <= corner.y
            && place.right >= corner.x + size.width as i32
            && place.bottom >= corner.y + size.height as i32
    };
    !front.GetClassName().is_ok_and(is_desktop) && window.available_monitors().any(covers)
}

#[cfg(not(windows))]
pub fn is_filled(_window: &Window) -> bool {
    false
}

/// The window that the Human works in.
#[cfg(windows)]
#[derive(Default)]
pub struct Front(Option<winsafe::HWND>);

#[cfg(windows)]
impl Front {
    pub fn remember(&mut self) {
        let front = winsafe::HWND::GetForegroundWindow();
        let is_own = |window: &winsafe::HWND| {
            window
                .GetWindowText()
                .is_ok_and(|title| title == "murmur card")
        };
        if let Some(front) = front.filter(|window| !is_own(window)) {
            self.0 = Some(front);
        }
    }

    pub fn give_back(&mut self) {
        if let Some(window) = &self.0 {
            window.SetForegroundWindow();
        }
    }
}

#[cfg(not(windows))]
#[derive(Default)]
pub struct Front;

#[cfg(not(windows))]
impl Front {
    pub fn remember(&mut self) {}
    pub fn give_back(&mut self) {}
}
