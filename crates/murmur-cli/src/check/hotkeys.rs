//! The keys that copy and paste. The program looks at them, and here it is
//! decided what that means.

use murmur_proto::Failure;

use super::{Check, Level, Repair};
use crate::explain;

/// What the program found out about the hotkeys of this machine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hotkeys {
    /// One of the keys that a program has which the system does not tell, and that program.
    pub taken: Option<(String, String)>,
    /// VoiceOver of macOS reads the screen now.
    pub voice_over: bool,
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
    /// murmur can press no keys on this desktop, so copy and paste take two steps.
    pub two_steps: bool,
    /// macOS would allow it, if the Human said so.
    pub not_allowed: bool,
    /// Whether Moonlight keeps every key of murmur on this computer. `None` without Moonlight.
    pub keeps_keys: Option<bool>,
    /// Why no notification can be shown, although its service seems to be there.
    pub no_notices: Option<Failure>,
}

/// The same name as where only the service is looked for.
pub const NOTICES: &str = "Notifications";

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
    if let Some(failure) = &hotkeys.no_notices {
        checks.push(Check::warning(
            NOTICES,
            "notify.unavailable",
            format!("nothing can show them: {}", failure.why),
            "what a copy or a paste did, and alerts for approvals",
            failure.fix.clone(),
        ));
    }
    if hotkeys.installed && hotkeys.not_allowed {
        checks.push(Check::warning(
            "Keys of other programs",
            "press.not_allowed",
            "macOS does not let murmur press keys",
            "one press for copy and one for paste; without it, press Cmd+C before and Cmd+V after them",
            "switch murmur on in System Settings, Privacy & Security, Accessibility",
        ));
    }
    if let Some((combo, by)) = hotkeys.taken.as_ref().filter(|_| hotkeys.installed) {
        checks.push(Check::warning(
            "Keys of other programs",
            "hotkey.taken",
            format!("{by} uses {combo} as well"),
            format!("{combo} can do something else than you want"),
            "change or clear this key in that program, or run `murmur hotkeys install --help`",
        ));
    }
    if hotkeys.installed && hotkeys.voice_over {
        checks.push(Check::warning(
            "VoiceOver",
            "hotkey.taken",
            "it is on, and has Ctrl+Option for its own keys",
            "a key of murmur, if VoiceOver has the same one",
            "test them with `murmur hotkeys test`; `murmur hotkeys install` can set others",
        ));
    }
    if let Some(keeps) = hotkeys.keeps_keys {
        const NAME: &str = "Moonlight";
        checks.push(match keeps {
            false => Check::ok(NAME, false, "the keys of murmur work in a stream"),
            true => Check::warning(
                NAME,
                "press.stream",
                "it keeps the keys of murmur, or they stay on this computer",
                "the keys of murmur in a stream: they do not reach the other computer",
                "see `murmur hotkeys`, which says what to change",
            ),
        });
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
    if hotkeys.two_steps {
        found +=
            "; this desktop lets no program press keys, so press Ctrl+V after the key for paste";
    }
    Check::ok(NAME, false, found)
}
