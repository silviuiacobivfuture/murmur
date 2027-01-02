//! Where on the desktop the floating window goes. In pixels, except on macOS,
//! where screens of different scales share one space of points.

use eframe::egui::{Rect, Vec2, pos2, vec2};
use winit::window::Window;

/// The largest it opens.
pub const SIZE: Vec2 = vec2(1120.0, 740.0);
/// What stays free around it on a small screen.
const AROUND: f32 = 32.0;

/// The part of a screen that no bar or dock takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub whole: Rect,
    pub free: Rect,
    /// How many of its units are one point.
    pub scale: f32,
}

impl Screen {
    /// The place in the middle for a window with a transparent `shade` around.
    pub fn middle(&self, shade: f32) -> Rect {
        let space = self.free.size() - Vec2::splat(2.0 * AROUND * self.scale);
        let size = (SIZE * self.scale).min(space).max(Vec2::splat(1.0));
        let place = Rect::from_center_size(self.free.center(), size);
        place.expand(shade * self.scale).round()
    }
}

/// Puts the window in the middle of the screen with the pointer, unless
/// `is_kept` and it is on that screen already. Does nothing if the desktop does
/// not say where that is. Wayland takes only the size.
pub fn place(window: &Window, shade: f32, is_kept: bool) {
    let Some(screen) = system::current(window) else {
        return;
    };
    if is_kept && outer(window).is_none_or(|place| screen.whole.contains(place.center())) {
        return;
    }
    let place = screen.middle(shade);
    system::put(window, place);
}

fn outer(window: &Window) -> Option<Rect> {
    let (corner, size) = (window.outer_position().ok()?, window.outer_size());
    let rect = in_pixels((corner.x, corner.y), (size.width, size.height));
    Some(rect / system::pixels_per_unit(window))
}

fn in_pixels(corner: (i32, i32), size: (u32, u32)) -> Rect {
    let size = vec2(size.0 as f32, size.1 as f32);
    Rect::from_min_size(pos2(corner.0 as f32, corner.1 as f32), size)
}

#[cfg(not(target_os = "macos"))]
fn monitor(window: &Window, pointer: Option<eframe::egui::Pos2>) -> Option<(Rect, f32)> {
    let known = window.available_monitors().map(|monitor| {
        let (corner, size) = (monitor.position(), monitor.size());
        let rect = in_pixels((corner.x, corner.y), (size.width, size.height));
        (rect, monitor.scale_factor() as f32)
    });
    let with_pointer = pointer.and_then(|at| known.into_iter().find(|(rect, _)| rect.contains(at)));
    with_pointer.or_else(|| {
        let monitor = window
            .current_monitor()
            .or_else(|| window.primary_monitor())?;
        let (corner, size) = (monitor.position(), monitor.size());
        let rect = in_pixels((corner.x, corner.y), (size.width, size.height));
        Some((rect, monitor.scale_factor() as f32))
    })
}

/// The main screen, or the one with the window if the system names none.
#[cfg(not(target_os = "macos"))]
fn main_one(window: &Window) -> Option<(Rect, f32)> {
    let found = window.primary_monitor();
    let monitor = found.or_else(|| window.current_monitor())?;
    let (corner, size) = (monitor.position(), monitor.size());
    let rect = in_pixels((corner.x, corner.y), (size.width, size.height));
    Some((rect, monitor.scale_factor() as f32))
}

#[cfg(not(target_os = "macos"))]
fn put_in_pixels(window: &Window, place: Rect) {
    use winit::dpi::{PhysicalPosition, PhysicalSize};
    let _ = window.request_inner_size(PhysicalSize::new(place.width(), place.height()));
    window.set_outer_position(PhysicalPosition::new(place.left(), place.top()));
}

#[cfg(target_os = "linux")]
#[path = "screen/linux.rs"]
pub mod system;
#[cfg(target_os = "macos")]
#[path = "screen/mac.rs"]
pub mod system;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
#[path = "screen/windows.rs"]
pub mod system;

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(x: f32, y: f32, width: f32, height: f32, scale: f32) -> Screen {
        let whole = Rect::from_min_size(pos2(x, y), vec2(width, height));
        let mut free = whole;
        free.min.y += 30.0;
        Screen { whole, free, scale }
    }

    #[test]
    fn it_opens_in_the_middle_of_the_free_area() {
        for screen in [
            screen(0.0, 0.0, 1920.0, 1080.0, 1.0),
            screen(-2560.0, 300.0, 2560.0, 1440.0, 1.0),
            screen(1920.0, 0.0, 3840.0, 2160.0, 2.0),
        ] {
            let place = screen.middle(0.0);
            assert_eq!(place.size(), SIZE * screen.scale);
            assert!((place.center() - screen.free.center()).length() <= 1.0);
        }
    }

    #[test]
    fn it_is_never_larger_than_the_free_area() {
        for screen in [
            screen(0.0, 0.0, 1024.0, 600.0, 1.0),
            screen(100.0, 100.0, 1920.0, 1080.0, 2.0),
        ] {
            assert!(screen.free.contains_rect(screen.middle(0.0)));
            // Its shadow fits too.
            assert!(
                screen
                    .free
                    .contains_rect(screen.middle(crate::chrome::SHADE))
            );
        }
    }
}
