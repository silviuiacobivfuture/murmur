//! Whether two windows on X11 belong to the same program.

use x11rb::{
    connection::Connection,
    protocol::{
        res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        xproto::Window,
    },
    rust_connection::RustConnection,
};

use crate::x11::XError;

/// All windows that came through one connection begin with the same bits.
pub(super) fn first(connection: &RustConnection, window: Window) -> u32 {
    window & !connection.setup().resource_id_mask
}

/// Some programs read the clipboard through a connection of its own. Then the process tells.
pub(super) fn is_same(connection: &RustConnection, one: Window, other: Window) -> bool {
    if first(connection, one) == first(connection, other) {
        return true;
    }
    let process = |window| process(connection, window).ok().flatten();
    process(one).is_some_and(|one| process(other) == Some(one))
}

fn process(connection: &RustConnection, window: Window) -> Result<Option<u32>, XError> {
    connection.res_query_version(1, 2)?.reply()?;
    let asked = ClientIdSpec {
        client: window,
        mask: ClientIdMask::LOCAL_CLIENT_PID,
    };
    let reply = connection.res_query_client_ids(&[asked])?.reply()?;
    let mut ids = reply.ids.iter().flat_map(|id| id.value.iter().copied());
    // Programs on another computer have none.
    Ok(ids.find(|id| *id != 0))
}
