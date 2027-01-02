//! Whether two windows on X11 belong to the same program.

use x11rb::{connection::Connection, protocol::xproto::Window, rust_connection::RustConnection};

use crate::x11;

/// All windows that came through one connection begin with the same bits.
pub(super) fn first(connection: &RustConnection, window: Window) -> u32 {
    window & !connection.setup().resource_id_mask
}

/// Some programs read the clipboard through a connection of its own. Then the process tells.
pub(super) fn is_same(connection: &RustConnection, one: Window, other: Window) -> bool {
    if first(connection, one) == first(connection, other) {
        return true;
    }
    let process = |window| x11::process(connection, window).ok().flatten();
    process(one).is_some_and(|one| process(other) == Some(one))
}
