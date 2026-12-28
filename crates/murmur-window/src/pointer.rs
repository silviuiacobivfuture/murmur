//! While files are dragged over a window, X11 sends it no pointer events. This
//! asks the display directly, so files can be dropped on a certain agent.

use crate::dropping::Pointer;

/// Without a display connection the drop still works, and the window then asks
/// who the files are for.
#[cfg(target_os = "linux")]
pub fn from_display() -> Option<Pointer> {
    use eframe::egui::{self, pos2};
    use x11rb::{connection::Connection, protocol::xproto::ConnectionExt};

    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    Some(Box::new(move |ctx: &egui::Context| {
        let pointer = connection.query_pointer(root).ok()?.reply().ok()?;
        let scale = ctx.pixels_per_point();
        let window = ctx.input(|input| input.viewport().inner_rect)?;
        let on_screen = pos2(f32::from(pointer.root_x), f32::from(pointer.root_y)) / scale;
        Some(on_screen - window.min.to_vec2())
    }))
}

#[cfg(not(target_os = "linux"))]
pub fn from_display() -> Option<Pointer> {
    None
}
