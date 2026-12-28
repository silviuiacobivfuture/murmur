use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowError {
    /// No desktop is running here, or this is a remote shell.
    NoDisplay,
    /// The system refused to open a window.
    Open(String),
    /// The background thread could not start.
    Background(String),
    /// Another window holds the lock, but does not answer.
    AlreadyOpen,
    /// The lock file could not be used.
    Lock(String),
    /// A choice for the window could not be kept.
    Preferences(String),
}

impl fmt::Display for WindowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoDisplay => "there is no desktop here for the murmur window",
            Self::Open(_) => "the murmur window could not be opened",
            Self::Background(_) => "the murmur window could not start its background work",
            Self::AlreadyOpen => {
                "the murmur window is already open but could not be brought to the front"
            }
            Self::Lock(_) => "the murmur window could not check whether it is already open",
            Self::Preferences(_) => "the settings of the murmur window could not be saved",
        })
    }
}

impl std::error::Error for WindowError {}

impl Diagnostic for WindowError {
    fn code(&self) -> &'static str {
        match self {
            Self::NoDisplay => "desktop.no_display",
            Self::Open(_) => "window.open",
            Self::Background(_) => "window.background",
            Self::AlreadyOpen => "window.already_open",
            Self::Lock(_) => "window.lock",
            Self::Preferences(_) => "window.preferences",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoDisplay => "neither DISPLAY nor WAYLAND_DISPLAY is set".into(),
            Self::AlreadyOpen => "it did not answer".into(),
            Self::Open(detail)
            | Self::Background(detail)
            | Self::Lock(detail)
            | Self::Preferences(detail) => detail.clone(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NoDisplay => "use the murmur command or the web page on this machine",
            Self::Open(_) | Self::Background(_) => "run `murmur doctor`",
            Self::AlreadyOpen => "close the other murmur window, then open it again",
            Self::Lock(_) => "check that you own the folder of the murmur socket",
            Self::Preferences(_) => "check that you can write to that file",
        }
        .into()
    }
}
