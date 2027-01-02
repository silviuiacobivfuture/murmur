//! Whether the hotkeys can work here, for `murmur hotkeys` and `murmur doctor`.

use std::time::{Duration, Instant};

use murmur_cli::Hotkeys as Report;
use murmur_desktop::{
    hotkeys::{Action, Hotkeys, Place},
    press::{self, Unpressed},
};
use murmur_proto::Failure;

use super::{KEYS, i3, installed_at, listener::State, place, refresh::Refreshed, rows};
use crate::{companion, settings::Settings};

/// How long the desktop part may take to start after the service.
const START: Duration = Duration::from_secs(3);

pub(super) struct Health {
    pub(super) place: Place,
    pub(super) installed: bool,
    /// Whether i3 uses the file with the keys. `None` if that is not known, or
    /// if there is no i3.
    pub(super) loaded: Option<bool>,
    /// What went wrong when murmur asked the system for the keys.
    pub(super) refused: Option<Failure>,
    /// Of the second set, those that another program has.
    pub(super) missing: Vec<Action>,
    pub(super) settings: Settings,
}

impl Health {
    pub(super) fn look(settings: Settings) -> Self {
        let place = place();
        let installed = installed_at(place);
        let state = State::read().filter(|_| installed && place.needs_listener());
        Self {
            place,
            installed,
            loaded: (installed && place == Place::I3)
                .then(i3::are_loaded)
                .flatten(),
            missing: state.iter().flat_map(|it| it.missing.clone()).collect(),
            refused: state
                .and_then(|state| state.failure)
                .or_else(|| Refreshed::read().failure.filter(|_| installed)),
            settings,
        }
    }
}

impl Health {
    /// Whether a second set works, which is for a stream of Moonlight.
    pub(super) fn has_second(&self) -> bool {
        let hotkeys = &self.settings.hotkeys;
        let works =
            |action: &Action| hotkeys.of(*action).count() > 1 && !self.missing.contains(action);
        self.installed
            && self.place != Place::Portal
            && !(cfg!(target_os = "macos") && hotkeys.also.is_empty())
            && hotkeys.second().is_some()
            && Action::ALL.iter().any(works)
    }

    /// What to know about two sets of keys, or why there is only one.
    pub(super) fn second_set(&self) -> Option<String> {
        let hotkeys = &self.settings.hotkeys;
        let second = hotkeys.second().filter(|_| self.installed)?;
        if self.place == Place::Portal {
            return Some("Your desktop holds only one set of keys for murmur.".into());
        }
        if cfg!(target_os = "macos") && hotkeys.also.is_empty() {
            return None;
        }
        let works =
            |action: &Action| hotkeys.of(*action).count() > 1 && !self.missing.contains(action);
        let left_out = Action::ALL.into_iter().filter(|action| !works(action));
        let left_out: Vec<_> = left_out.map(|it| second.get(it).to_string()).collect();
        let mut about = String::new();
        if left_out.len() < Action::ALL.len() {
            about += "Both sets of keys work. The second set is for a Moonlight stream, which \
                      takes those with Ctrl+Alt+Shift. They reach the other computer \
                      if \"Capture system keyboard shortcuts\" is on in Moonlight.";
        }
        if !left_out.is_empty() {
            about += &format!(
                " Another program uses {}, so murmur does not.",
                left_out.join(", ")
            );
        }
        Some(about.trim_start().to_owned())
    }
}

/// The command that sets the usual keys, if these are others.
pub(super) fn usual(hotkeys: &Hotkeys) -> Option<String> {
    let usual = Hotkeys::default();
    let options: Vec<_> = KEYS
        .iter()
        .filter(|(action, ..)| !hotkeys.of(*action).any(|it| it == usual.get(*action)))
        .map(|(action, option, ..)| format!("--{option} {}", usual.get(*action)))
        .collect();
    (!options.is_empty()).then(|| format!("murmur hotkeys install {}", options.join(" ")))
}

/// For `murmur doctor`. `None` if there is no desktop, as on a server.
pub fn report(daemon_runs: bool) -> Option<Report> {
    let health = Health::look(Settings::load());
    if health.place == Place::Nowhere {
        return None;
    }
    let mut keys = rows(&health.settings.hotkeys, health.place).into_iter();
    // The order of the table: copy, add, paste, window.
    let copy = keys.next().map(|(keys, _)| keys).unwrap_or_default();
    let paste = keys.nth(1).map(|(keys, _)| keys).unwrap_or_default();
    Some(Report {
        place: health.place.name().into(),
        installed: health.installed,
        copy,
        paste,
        usual: usual(&health.settings.hotkeys),
        not_loaded: health.loaded == Some(false),
        no_desktop_part: daemon_runs && !desktop_part_runs(),
        two_steps: press::problem() == Some(Unpressed::Impossible),
        not_allowed: press::problem() == Some(Unpressed::NotAllowed),
        refused: health.refused,
        no_notices: crate::companion::cannot_show(),
    })
}

/// It starts a moment after the service, which may have been restarted just now.
fn desktop_part_runs() -> bool {
    let begun = Instant::now();
    loop {
        if companion::is_running() {
            return true;
        }
        if begun.elapsed() > START {
            return false;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkeys::with_modifiers;

    #[test]
    fn the_command_for_the_usual_keys_names_only_those_that_differ() {
        assert_eq!(usual(&Hotkeys::default()), None);
        assert_eq!(
            usual(&with_modifiers("Super+Alt+Shift").unwrap()).unwrap(),
            "murmur hotkeys install --copy Ctrl+Alt+Shift+C --add Ctrl+Alt+Shift+Equal \
             --paste Ctrl+Alt+Shift+V --window Ctrl+Alt+Shift+M"
        );
        let mut one = Hotkeys::default();
        one.set(Action::Window, "F9".parse().unwrap());
        assert_eq!(
            usual(&one).unwrap(),
            "murmur hotkeys install --window Ctrl+Alt+Shift+M"
        );
    }
}
