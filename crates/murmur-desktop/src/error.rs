use std::{fmt, path::PathBuf};

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DesktopError {
    NoDisplay(String),
    /// Such as GNOME on Wayland.
    NoPlaces,
    ClipboardEmpty,
    /// Holds the formats that were offered.
    ClipboardUnsupported(Vec<String>),
    ClipboardTooLarge,
    ClipboardTimeout,
    Clipboard(String),
    Notifications(String),
    InvalidHotkey {
        input: String,
        why: String,
    },
    /// The combination, and what already uses it.
    HotkeyTaken {
        combo: String,
        by: String,
    },
    Hotkeys(String),
    NoI3Config,
    /// A file murmur would write exists and is not murmur's.
    NotOurs(PathBuf),
    /// A command that cannot be written to an i3 config safely.
    UnsafeCommand(String),
    File {
        path: PathBuf,
        detail: String,
    },
}

impl DesktopError {
    pub(crate) fn file(path: &std::path::Path, error: &std::io::Error) -> Self {
        Self::File {
            path: path.to_owned(),
            detail: error.to_string(),
        }
    }
}

impl fmt::Display for DesktopError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDisplay(_) => f.write_str("there is no graphical display to use"),
            Self::NoPlaces => f.write_str("this desktop lets no program place a card"),
            Self::ClipboardEmpty => f.write_str("the clipboard is empty"),
            Self::ClipboardUnsupported(_) => {
                f.write_str("the clipboard holds something murmur cannot send")
            }
            Self::ClipboardTooLarge => f.write_str("the clipboard contents are too large"),
            Self::ClipboardTimeout => {
                f.write_str("the program that owns the clipboard did not answer")
            }
            Self::Clipboard(_) => f.write_str("the clipboard could not be used"),
            Self::Notifications(_) => f.write_str("system notifications are not available"),
            Self::InvalidHotkey { input, .. } => write!(f, "{input:?} is not a usable hotkey"),
            Self::HotkeyTaken { combo, .. } => write!(f, "{combo} is already in use"),
            Self::Hotkeys(_) => f.write_str("hotkeys could not be registered"),
            Self::NoI3Config => f.write_str("no i3 config file was found"),
            Self::NotOurs(path) => write!(f, "{} was not written by murmur", path.display()),
            Self::UnsafeCommand(command) => {
                write!(f, "{command:?} cannot be used in an i3 config")
            }
            Self::File { path, .. } => write!(f, "{} could not be used", path.display()),
        }
    }
}

impl std::error::Error for DesktopError {}

impl Diagnostic for DesktopError {
    fn code(&self) -> &'static str {
        match self {
            Self::NoDisplay(_) => "desktop.no_display",
            Self::NoPlaces => "desktop.no_places",
            Self::ClipboardEmpty => "clipboard.empty",
            Self::ClipboardUnsupported(_) => "clipboard.unsupported",
            Self::ClipboardTooLarge => "clipboard.too_large",
            Self::ClipboardTimeout => "clipboard.timeout",
            Self::Clipboard(_) => "clipboard.failed",
            Self::Notifications(_) => "notify.unavailable",
            Self::InvalidHotkey { .. } => "hotkey.invalid",
            Self::HotkeyTaken { .. } => "hotkey.taken",
            Self::Hotkeys(_) => "hotkey.failed",
            Self::NoI3Config => "i3.no_config",
            Self::NotOurs(_) => "i3.not_ours",
            Self::UnsafeCommand(_) => "i3.unsafe_command",
            Self::File { .. } => "desktop.file",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoDisplay(detail)
            | Self::Clipboard(detail)
            | Self::Notifications(detail)
            | Self::Hotkeys(detail)
            | Self::File { detail, .. } => detail.clone(),
            Self::NoPlaces => {
                "its Wayland has no layer shell, as with GNOME, so the notifications of the \
                 system are used instead"
                    .into()
            }
            Self::ClipboardEmpty => "nothing has been copied yet".into(),
            Self::ClipboardUnsupported(formats) if formats.is_empty() => {
                "it is not text, an image or files".into()
            }
            Self::ClipboardUnsupported(formats) => format!(
                "it is not text, an image or files, but {}",
                formats.join(", ")
            ),
            Self::ClipboardTooLarge => format!(
                "murmur reads at most {} MiB from the clipboard",
                crate::clipboard::MAX_BYTES / (1024 * 1024)
            ),
            Self::ClipboardTimeout => "it may be busy or frozen".into(),
            Self::InvalidHotkey { why, .. } => why.clone(),
            Self::HotkeyTaken { by, .. } => format!("it is used by {by}"),
            Self::NoI3Config => "i3 is using its built-in settings, or is not installed".into(),
            Self::NotOurs(_) => "murmur never replaces files it did not write".into(),
            Self::UnsafeCommand(_) => {
                "it has characters that i3 or the shell would interpret".into()
            }
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NoDisplay(_) => {
                "run murmur from your desktop session; if the daemon started before it, \
                 run `murmur service restart` there"
            }
            Self::NoPlaces => "nothing to do; set the place in the settings of your desktop",
            Self::ClipboardEmpty => "copy something, then try again",
            Self::ClipboardUnsupported(_) => "copy text, an image or files, then try again",
            Self::ClipboardTooLarge => "save it to a file and send that instead",
            Self::ClipboardTimeout => "copy it again, then retry",
            Self::Clipboard(_) => "try again; if it repeats, run `murmur doctor`",
            Self::Notifications(_) => "start a notification service, such as dunst",
            Self::InvalidHotkey { .. } => {
                "use modifiers and one key, such as Ctrl+Alt+Super+C or Super+F9"
            }
            Self::HotkeyTaken { .. } => "choose another combination, or free this one",
            Self::Hotkeys(_) => "choose another combination, or run `murmur doctor`",
            Self::NoI3Config => "run `i3-config-wizard`, then try again",
            Self::NotOurs(_) => "move or rename that file, then try again",
            Self::UnsafeCommand(_) => {
                "install murmur in a folder with only letters, digits and - _ . in its path"
            }
            Self::File { .. } => "check that the file and its folder are readable and writable",
        }
        .into()
    }
}
