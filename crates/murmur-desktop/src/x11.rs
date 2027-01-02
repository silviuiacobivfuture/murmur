//! What the clipboard and the badge share when talking to the X server.

use x11rb::{
    COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT,
    connection::Connection,
    errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError},
    protocol::{
        Event,
        res::{ClientIdMask, ClientIdSpec, ConnectionExt as _},
        xproto::{
            Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, PropMode, Window,
            WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

use crate::DesktopError;

/// Connects to `display`, or to `$DISPLAY` if it is `None`. Returns the
/// connection and its root window.
pub(crate) fn connect(display: Option<&str>) -> Result<(RustConnection, Window), DesktopError> {
    let failed = |error: ConnectError| DesktopError::NoDisplay(error.to_string());
    if display.is_none() && std::env::var_os("DISPLAY").is_none() {
        return Err(DesktopError::NoDisplay("DISPLAY is not set".into()));
    }
    let (connection, screen) = RustConnection::connect(display).map_err(failed)?;
    let root = connection
        .setup()
        .roots
        .get(screen)
        .ok_or_else(|| DesktopError::NoDisplay("the X server has no screen".into()))?
        .root;
    Ok((connection, root))
}

pub(crate) fn atom(connection: &RustConnection, name: &str) -> Result<Atom, ReplyError> {
    Ok(connection
        .intern_atom(false, name.as_bytes())?
        .reply()?
        .atom)
}

/// A property made of 32-bit values. Empty if it is not set.
pub(crate) fn values(
    connection: &RustConnection,
    window: Window,
    property: Atom,
) -> Result<Vec<u32>, ReplyError> {
    let reply = connection
        .get_property(false, window, property, AtomEnum::ANY, 0, 64 * 1024)?
        .reply()?;
    Ok(reply.value32().map(Iterator::collect).unwrap_or_default())
}

/// The server's own time. Programs compare it to find out which of two things came last.
pub(crate) fn time(display: Option<&str>) -> Result<u32, DesktopError> {
    let (connection, root) = connect(display)?;
    Ok(time_on(&connection, root)?)
}

fn time_on(connection: &RustConnection, root: Window) -> Result<u32, XError> {
    let window = connection.generate_id()?;
    let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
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
        &events,
    )?;
    // Any change of a property is answered with the time.
    let name = atom(connection, "MURMUR_TIME")?;
    connection.change_property8(PropMode::APPEND, window, name, AtomEnum::STRING, b"x")?;
    connection.flush()?;
    loop {
        if let Event::PropertyNotify(event) = connection.wait_for_event()? {
            return Ok(event.time);
        }
    }
}

/// The three ways an X request fails, as one text.
#[derive(Debug)]
pub(crate) struct XError(pub String);

macro_rules! from_x {
    ($($source:ty),+) => {
        $(impl From<$source> for XError {
            fn from(error: $source) -> Self {
                Self(error.to_string())
            }
        })+
    };
}

from_x!(ConnectionError, ReplyError, ReplyOrIdError);

/// The process that opened a window, also if it runs in a box of its own.
pub(crate) fn process(connection: &RustConnection, window: Window) -> Result<Option<u32>, XError> {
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
