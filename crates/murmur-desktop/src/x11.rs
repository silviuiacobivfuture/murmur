//! What the clipboard and the badge share when talking to the X server.

use x11rb::{
    connection::Connection,
    errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError},
    protocol::xproto::{Atom, AtomEnum, ConnectionExt, Window},
    rust_connection::RustConnection,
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
