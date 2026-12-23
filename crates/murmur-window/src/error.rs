use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    /// The window is offered only where i3 is running.
    NoI3,
    /// The system refused to open a window.
    Open(String),
    /// The background thread could not start.
    Background(String),
    /// Another window holds the lock, but i3 cannot find it.
    AlreadyOpen,
    /// The lock file could not be used.
    Lock(String),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoI3 => "the murmur window needs the i3 window manager",
            Self::Open(_) => "the murmur window could not be opened",
            Self::Background(_) => "the murmur window could not start its background work",
            Self::AlreadyOpen => "the murmur window is already open but could not be focused",
            Self::Lock(_) => "the murmur window could not check whether it is already open",
        })
    }
}

impl std::error::Error for WindowError {}

impl Diagnostic for WindowError {
    fn code(&self) -> &'static str {
        match self {
            Self::NoI3 => "window.no_i3",
            Self::Open(_) => "window.open",
            Self::Background(_) => "window.background",
            Self::AlreadyOpen => "window.already_open",
            Self::Lock(_) => "window.lock",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoI3 => "i3 did not answer on its local socket".into(),
            Self::AlreadyOpen => "i3 lists no window with the class murmur".into(),
            Self::Open(detail) | Self::Background(detail) | Self::Lock(detail) => detail.clone(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NoI3 => "use the murmur command or the mobile page on this machine",
            Self::Open(_) | Self::Background(_) => "run `murmur doctor`",
            Self::AlreadyOpen => "close the other murmur window, then open it again",
            Self::Lock(_) => "check that you own the folder of the murmur socket",
        }
        .into()
    }
}
