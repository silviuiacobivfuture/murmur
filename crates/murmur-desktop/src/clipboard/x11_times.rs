//! When something was marked or copied on X11. A program should say that itself, but many
//! terminals do not. So the desktop part of murmur watches, and keeps the two times on a
//! window of its own, where `murmur copy` finds them. What was copied is never read.

use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{
            Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, PropMode, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::{
    DesktopError,
    x11::{self, XError},
};

const NAME: &str = "MURMUR_SELECTION_TIMES";

/// On a window of murmur that has an older copy again: when that was copied.
const COPIED: &str = "MURMUR_COPIED";

/// Says it with the window that gets the selection. `CURRENT_TIME` if nobody knows.
pub(super) fn say(connection: &RustConnection, window: Window, time: u32) -> Result<(), XError> {
    let (name, kind) = (x11::atom(connection, COPIED)?, AtomEnum::CARDINAL);
    connection.change_property32(PropMode::REPLACE, window, name, kind, &[time])?;
    Ok(())
}

pub(super) fn said(connection: &RustConnection, owner: Window) -> Option<u32> {
    let name = x11::atom(connection, COPIED).ok()?;
    x11::values(connection, owner, name).ok()?.first().copied()
}

/// Watches until the X server ends.
pub fn watch(display: Option<&str>) -> Result<(), DesktopError> {
    let (connection, root) = x11::connect(display)?;
    Ok(follow(&connection, root)?)
}

fn follow(connection: &RustConnection, root: Window) -> Result<(), XError> {
    let window = connection.generate_id()?;
    connection.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )?;
    let name = x11::atom(connection, NAME)?;
    connection.xfixes_query_version(5, 0)?.reply()?;
    let all = SelectionEventMask::SET_SELECTION_OWNER
        | SelectionEventMask::SELECTION_WINDOW_DESTROY
        | SelectionEventMask::SELECTION_CLIENT_CLOSE;
    let selections = [
        AtomEnum::PRIMARY.into(),
        x11::atom(connection, "CLIPBOARD")?,
    ];
    // For each: the selection, its owner and the time.
    let mut times = Vec::new();
    for selection in selections {
        connection.xfixes_select_selection_input(window, selection, all)?;
        times.push([selection, NONE, CURRENT_TIME]);
    }
    connection.set_selection_owner(window, name, CURRENT_TIME)?;
    connection.flush()?;
    loop {
        let Event::XfixesSelectionNotify(event) = connection.wait_for_event()? else {
            continue;
        };
        for known in &mut times {
            if known[0] == event.selection {
                *known = [event.selection, event.owner, event.timestamp];
            }
        }
        let (kind, values) = (AtomEnum::CARDINAL, times.concat());
        connection.change_property32(PropMode::REPLACE, window, name, kind, &values)?;
        connection.flush()?;
    }
}

/// When `owner` took the selection. `None` if nobody watched.
pub(super) fn seen(connection: &RustConnection, selection: Atom, owner: Window) -> Option<u32> {
    let name = x11::atom(connection, NAME).ok()?;
    let watcher = connection.get_selection_owner(name).ok()?.reply().ok()?;
    let window = Some(watcher.owner).filter(|window| *window != NONE)?;
    let values = x11::values(connection, window, name).ok()?;
    let mut all = values.as_chunks::<3>().0.iter();
    let known = all.find(|known| known[0] == selection && known[1] == owner)?;
    Some(known[2]).filter(|time| *time != CURRENT_TIME)
}
