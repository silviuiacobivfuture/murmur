//! macOS. Everything is in points from the top left corner of the main screen,
//! as winit has it, while AppKit counts from the bottom left.

use eframe::egui::{Rect, ViewportBuilder, pos2, vec2};
use objc2_app_kit::{NSApplication, NSEvent, NSScreen, NSWindowCollectionBehavior};
use objc2_foundation::{MainThreadMarker, NSRect};
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    window::Window,
};

use super::Screen;
use crate::chrome::Chrome;

pub fn chrome(_is_wayland: bool) -> Chrome {
    Chrome::by_system(false)
}

/// The screen with the pointer.
fn with_pointer() -> Option<Screen> {
    let screens = NSScreen::screens(MainThreadMarker::new()?);
    // The first one has the origin of all.
    let height = screens.firstObject()?.frame().size.height;
    let turned = |rect: NSRect| {
        let (corner, size) = (rect.origin, rect.size);
        let top = height - corner.y - size.height;
        let size = vec2(size.width as f32, size.height as f32);
        Rect::from_min_size(pos2(corner.x as f32, top as f32), size)
    };
    let pointer = NSEvent::mouseLocation();
    let pointer = pos2(pointer.x as f32, (height - pointer.y) as f32);
    let main = NSScreen::mainScreen(MainThreadMarker::new()?);
    let found = screens
        .iter()
        .find(|screen| turned(screen.frame()).contains(pointer));
    let screen = found.or(main)?;
    Some(Screen {
        whole: turned(screen.frame()),
        free: turned(screen.visibleFrame()),
        scale: 1.0,
    })
}

/// Places it before it is there, since it would change its scale on the way to
/// another screen.
pub fn before(viewport: ViewportBuilder) -> ViewportBuilder {
    let Some(screen) = with_pointer() else {
        return viewport;
    };
    let place = screen.middle(0.0);
    viewport
        .with_position(place.min)
        .with_inner_size(place.size())
}

pub fn current(_window: &Window) -> Option<Screen> {
    with_pointer()
}

pub fn put(window: &Window, place: Rect) {
    window.set_outer_position(LogicalPosition::new(place.left(), place.top()));
    let _ = window.request_inner_size(LogicalSize::new(place.width(), place.height()));
    // Its height counts from the bottom, so it moved with the new size.
    window.set_outer_position(LogicalPosition::new(place.left(), place.top()));
}

pub fn pixels_per_unit(window: &Window) -> f32 {
    window.scale_factor() as f32
}

/// Lets it open over a program that fills the screen, and come to the space
/// where the Human is instead of taking them to where it was.
pub fn prepare(_window: &Window, _shade: f32) {
    let Some(main) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(main).windows() {
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::MoveToActiveSpace
                | NSWindowCollectionBehavior::FullScreenAuxiliary,
        );
    }
}

/// Hiding gives the focus back to the program that had it. Ending alone leaves
/// that to chance.
pub fn leave() {
    if let Some(main) = MainThreadMarker::new() {
        NSApplication::sharedApplication(main).hide(None);
    }
}

/// The window itself knows it.
pub fn is_in_front(_window: &Window) -> Option<bool> {
    None
}

/// The command for the focus is enough.
pub fn raise(_window: &Window) {}
