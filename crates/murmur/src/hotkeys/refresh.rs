//! `murmur hotkeys refresh`: brings the keys in order after an update, with
//! nobody there to answer. It is one of the steps in `moving_on`, and a command of its own
//! for 0.8 and older, which run it when they installed this version.

use std::{fs, path::PathBuf, time::Duration};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::hotkeys::{Action, Hotkeys, Place};
use murmur_proto::{Failure, MovedStep, StepState, UpdateStep};
use serde::{Deserialize, Serialize};

use super::{
    edited,
    health::usual,
    installed_at,
    listener::{self, State},
    place, setup, taken,
};
use crate::{Outcome, companion, moving_on::Turn, settings::Settings};

/// How long the desktop part may take to ask the system for the new keys.
const PATIENCE: Duration = Duration::from_secs(8);
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What became of the keys at the last update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Refreshed {
    pub(crate) version: String,
    /// What is new, for people.
    pub(crate) change: Option<String>,
    pub(crate) failure: Option<Failure>,
    /// The keys were set up by a version that has these usual keys.
    pub(super) is_settled: bool,
}

fn file() -> PathBuf {
    murmur_cli::data_folder().join("hotkeys-update.json")
}

impl Refreshed {
    pub(crate) fn read() -> Self {
        let json = fs::read(file()).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    fn write(&self) {
        let json = serde_json::to_vec(self).unwrap_or_default();
        // Without it, the next start tries again.
        let _ = fs::write(file(), json);
    }

    /// The keys were set up since, so what was told then is over.
    pub(super) fn settle() {
        Self {
            change: None,
            failure: None,
            is_settled: true,
            ..Self::read()
        }
        .write();
    }
}

pub(super) async fn run(matches: &ArgMatches) -> Outcome {
    let json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let (now, is_news) = tokio::task::block_in_place(|| {
        let mut turn = Turn::begin()?;
        let now = refresh(&mut turn);
        let is_news = !json && !turn.record.told;
        if is_news && now.as_ref().is_some_and(|now| now.change.is_some()) {
            turn.record.told = true;
            turn.write()?;
        }
        Ok::<_, Failure>((now, is_news))
    })?;
    let Some(now) = now else {
        return Ok(exit::OK);
    };
    if json {
        // For the update, which tells it in its own words.
        println!("{}", serde_json::to_string(&now).unwrap_or_default());
    } else if let Some(change) = now.change.as_ref().filter(|_| is_news) {
        // An older version updated this machine, and says nothing about it.
        companion::tell_if_wanted("murmur is updated", |_| change.clone()).await;
    }
    match now.failure {
        Some(failure) if !json => {
            companion::show_problem(failure.clone());
            Err(failure)
        }
        Some(_) => Ok(exit::FAILED),
        None => Ok(exit::OK),
    }
}

/// What became of the keys.
struct Went {
    step: MovedStep,
    /// Something is new for the Human, or waits for them.
    is_news: bool,
}

fn went(state: StepState, said: impl Into<String>) -> Went {
    Went {
        step: MovedStep::new(UpdateStep::Keys, state, said),
        is_news: state != StepState::Done,
    }
}

impl Went {
    fn because(self, why: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            step: self.step.because(why, fix),
            ..self
        }
    }

    /// For a notice and for `murmur hotkeys`.
    fn change(&self) -> Option<String> {
        let all = [&self.step.said, &self.step.why, &self.step.fix];
        let all = all.iter().filter(|part| !part.is_empty());
        let all = all.map(|part| {
            // Its name has no capital letter, also where a sentence begins.
            if part.starts_with("murmur") {
                return format!("{}.", part.trim_end_matches('.'));
            }
            let mut letters = part.trim_end_matches('.').chars();
            let first = letters.next().into_iter().flat_map(char::to_uppercase);
            format!("{}{}.", first.collect::<String>(), letters.as_str())
        });
        self.is_news.then(|| all.collect::<Vec<_>>().join(" "))
    }
}

/// `None` where there are no keys, or no desktop to look at.
pub(crate) fn refresh(turn: &mut Turn) -> Option<Refreshed> {
    let place = place();
    let last = Refreshed::read();
    if place == Place::Nowhere {
        // The desktop part does it at the login. Without a version, there never was a desktop.
        let is_settled = last.is_settled || turn.record.keys_settled || last.version.is_empty();
        let waits = !is_settled && Settings::load().hotkeys.are_old();
        let said = "the keys become the new ones at the next login";
        let step = || MovedStep::new(UpdateStep::Keys, StepState::Login, said);
        let _ = turn.note(UpdateStep::Keys, waits.then(step));
        return None;
    }
    let was_settled = last.is_settled || turn.record.keys_settled;
    let mut now = Refreshed {
        version: VERSION.into(),
        ..Refreshed::default()
    };
    if !installed_at(place) {
        now.is_settled = was_settled;
        now.write();
        let _ = turn.note(UpdateStep::Keys, None);
        return None;
    }
    let step = match bring_in_order(place, was_settled, turn) {
        Ok(went) => {
            // The service and the update can both come here for one update.
            turn.record.keys_begun = false;
            // What waited then is right now.
            let before = turn.record.step(UpdateStep::Keys);
            let before = before.filter(|before| !before.is_open()).cloned();
            let told = last
                .change
                .filter(|_| last.version == VERSION && before.is_some());
            let is_same = went.step.state == StepState::Done && told.is_some();
            now.change = went.change().or(told);
            before.filter(|_| is_same).unwrap_or(went.step)
        }
        Err(failure) => {
            let message = "murmur is updated, but its hotkeys are not".into();
            let why = format!("{}: {}", failure.message, failure.why);
            let step = MovedStep::new(
                UpdateStep::Keys,
                StepState::Failed,
                "the keys are not set up",
            );
            let step = step.because(&why, &failure.fix);
            now.failure = Some(Failure {
                message,
                why,
                ..failure
            });
            step
        }
    };
    now.is_settled = was_settled || (now.failure.is_none() && step.state != StepState::Login);
    now.write();
    turn.record.keys_settled = now.is_settled;
    let _ = turn.note(UpdateStep::Keys, Some(step));
    Some(now)
}

fn bring_in_order(place: Place, was_settled: bool, turn: &mut Turn) -> Result<Went, Failure> {
    let before = Settings::read()?.hotkeys;
    // If a change was cut in the middle, half of it is no choice of the Human.
    if !turn.record.keys_begun
        && let Some(file) = edited::by_hand(place)?
    {
        let fix = match usual(&before) {
            Some(command) => format!("for the new keys, run `{command}`"),
            None => "to write them again, run `murmur hotkeys install`".into(),
        };
        let mut kept = went(StepState::Kept, "your keys stay as they are");
        // Whoever has the usual keys, or chose others, misses nothing.
        kept.is_news = before.are_old() && !was_settled;
        return Ok(kept.because(format!("you changed {file} yourself"), fix));
    }
    turn.record.keys_begun = true;
    turn.write()?;
    // Since then, keys like the old ones are a choice of the Human.
    if was_settled || !before.are_old() {
        if !place.needs_listener() {
            // For a new version of the lines that murmur writes.
            setup::apply(&before)?;
            return Ok(went(StepState::Done, "the keys are up to date"));
        }
        let now = went(StepState::Done, "the keys are up to date");
        // The desktop can have kept them longer than the first look waited.
        let is_same = place == Place::Portal && before == Hotkeys::default();
        return Ok(is_same
            .then(|| kept_by_desktop(State::read()))
            .flatten()
            .unwrap_or(now));
    }
    let after = Hotkeys::default();
    if let Some(taken) = taken(place, &after, true)? {
        return stay(place, &before, &taken);
    }
    let mut done = went(StepState::Done, change(&before, &after));
    done.is_news = true;
    if !place.needs_listener() {
        setup::apply(&after)?;
        return Ok(done);
    }
    State::forget();
    setup::save(&after, true)?;
    // Nobody knows who has a key there before murmur asks for it.
    let state = listener::wait(PATIENCE);
    if let Some(failure) = state.as_ref().and_then(|state| state.failure.as_ref()) {
        let taken = format!("{}: {}", failure.message, failure.why);
        return stay(place, &before, &taken);
    }
    if place == Place::Portal {
        if let Some(kept) = kept_by_desktop(state) {
            return Ok(kept);
        }
        done.step.why = "your desktop may ask you, or keep the old ones".into();
        done.step.fix = "if so, allow them or change them in the settings of your desktop".into();
    }
    Ok(done)
}

/// Each key that is new, beside the one that it replaces.
fn change(before: &Hotkeys, after: &Hotkeys) -> String {
    let verbs = [
        (Action::SendClipboard, "copies"),
        (Action::History, "pastes"),
        (Action::AddFiles, "adds"),
        (Action::Window, "opens murmur"),
    ];
    let all =
        verbs.map(|(it, verb)| format!("{} {verb} (before: {})", after.get(it), before.get(it)));
    format!(
        "murmur has new keys: {}. The old ones are gone",
        all.join(", ")
    )
}

/// KDE and Hyprland keep the keys that they once gave, whatever a program asks for.
fn kept_by_desktop(state: Option<State>) -> Option<Went> {
    let keys = state?.keys;
    let old: Vec<_> = keys.iter().filter(|(_, keys)| is_old(keys)).collect();
    if old.is_empty() {
        return None;
    }
    let old: Vec<_> = old.iter().map(|(_, keys)| keys.as_str()).collect();
    let said = format!("your desktop keeps the old keys: {}", old.join(", "));
    Some(went(StepState::Waits, said).because(
        "only you can change keys that it gave to a program",
        "in its settings for shortcuts, give murmur the keys with Ctrl+Alt+Super",
    ))
}

/// As the desktop calls them. All old sets have Shift, and the new one has not.
fn is_old(keys: &str) -> bool {
    keys.to_lowercase().contains("shift")
}

/// Never some of both sets, which nobody could remember.
fn stay(place: Place, before: &Hotkeys, taken: &str) -> Result<Went, Failure> {
    if place.needs_listener() {
        setup::save(before, true)?;
    } else {
        setup::apply(before)?;
    }
    let said = "murmur has new keys, with Ctrl+Alt+Super, but the keys of murmur stay as they \
                were here";
    Ok(went(StepState::Kept, said).because(
        taken,
        "`murmur hotkeys` shows them, and the command for the new ones",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_names_old_and_new_keys() {
        let old = crate::hotkeys::with_modifiers("Ctrl+Alt+Shift").unwrap();
        let said = change(&old, &Hotkeys::default());
        for part in [
            "Ctrl+Alt+Super+C copies (before: Ctrl+Alt+Shift+C)",
            "Ctrl+Alt+Super+M opens murmur (before: Ctrl+Alt+Shift+M)",
        ] {
            assert!(said.contains(part), "{said}");
        }
    }

    #[test]
    fn a_desktop_that_kept_old_keys_is_told_to_the_human() {
        let state = |keys: &str| State {
            failure: None,
            keys: vec![(Action::History, keys.into())],
        };
        assert!(kept_by_desktop(None).is_none());
        assert!(kept_by_desktop(Some(state("Ctrl+Alt+Meta+V"))).is_none());
        let kept = kept_by_desktop(Some(state("Ctrl+Alt+Shift+V"))).unwrap();
        assert!(kept.step.is_open() && kept.change().unwrap().contains("Ctrl+Alt+Shift+V"));
    }
}
