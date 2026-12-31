//! The keys that copy and paste. The program looks at them, and here it is
//! decided what that means.

use murmur_proto::Failure;

use super::{Check, Level, Repair};
use crate::explain;

/// What the program found out about the hotkeys of this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hotkeys {
    /// Where they are set up, such as "i3".
    pub place: String,
    pub installed: bool,
    pub copy: String,
    pub paste: String,
    /// The command that sets the usual keys, if these are others.
    pub usual: Option<String>,
    /// i3 does not use the file with the keys.
    pub not_loaded: bool,
    /// The background service runs, but not its part for the desktop.
    pub no_desktop_part: bool,
    /// The system or the desktop refused them.
    pub refused: Option<Failure>,
}

pub fn hotkeys(hotkeys: &Hotkeys) -> Vec<Check> {
    let mut checks = vec![keys(hotkeys)];
    if hotkeys.no_desktop_part {
        checks.push(
            Check::warning(
                "Desktop part",
                "desktop.not_running",
                "the part of murmur that works on the desktop does not run",
                "notifications, and on some desktops the hotkeys",
                "murmur service restart",
            )
            .repaired_by(Repair::RestartService),
        );
    }
    checks
}

fn keys(hotkeys: &Hotkeys) -> Check {
    const NAME: &str = "Hotkeys";
    let Hotkeys {
        place, copy, paste, ..
    } = hotkeys;
    if !hotkeys.installed {
        return Check::warning(
            NAME,
            "hotkey.not_installed",
            "the keys to copy and paste between machines are not set up",
            "the keys do nothing here; `murmur copy` and `murmur paste` work",
            "murmur hotkeys install",
        )
        .repaired_by(Repair::Hotkeys);
    }
    if let Some(failure) = &hotkeys.refused {
        return Check {
            level: Level::Problem,
            fix: Some(failure.fix.clone()),
            code: explain::find(&failure.code).map(|known| known.code),
            ..Check::ok(NAME, false, format!("{}: {}", failure.message, failure.why))
        };
    }
    if hotkeys.not_loaded {
        return Check {
            required: false,
            ..Check::bad(
                NAME,
                "hotkey.not_loaded",
                "i3 has not loaded the keys of murmur, so they do nothing",
                "i3-msg reload",
            )
        }
        .repaired_by(Repair::ReloadI3);
    }
    let mut found = format!("{copy} copies and {paste} pastes, in {place}");
    if hotkeys.usual.is_some() {
        found += "; these are not the usual keys, and `murmur hotkeys` tells you more";
    }
    Check::ok(NAME, false, found)
}
