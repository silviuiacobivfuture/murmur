//! `murmur hotkeys refresh`: brings the keys in order after an update, with
//! nobody there to answer. The update runs it, and the desktop part does so
//! when it starts as a new version, since not every update has a desktop.

use std::{fs, path::PathBuf, time::Duration};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::hotkeys::{Hotkeys, Place};
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use super::{
    installed_at,
    listener::{self, State},
    place, setup, taken,
};
use crate::{Outcome, companion, settings::Settings};

/// How long the desktop part may take to ask the system for the new keys.
const PATIENCE: Duration = Duration::from_secs(8);
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What became of the keys at the last update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Refreshed {
    version: String,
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
    pub(super) fn read() -> Self {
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
    let Some(now) = tokio::task::block_in_place(refresh) else {
        return Ok(exit::OK);
    };
    if json {
        // For the update, which tells it in its own words.
        println!("{}", serde_json::to_string(&now).unwrap_or_default());
    } else if let Some(change) = &now.change {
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

/// `None` where there are no keys, or no desktop to look at.
fn refresh() -> Option<Refreshed> {
    let place = place();
    if place == Place::Nowhere {
        return None;
    }
    let last = Refreshed::read();
    let mut now = Refreshed {
        version: VERSION.into(),
        ..Refreshed::default()
    };
    if !installed_at(place) {
        now.is_settled = last.is_settled;
        now.write();
        return None;
    }
    match bring_in_order(place, last.is_settled) {
        Ok(change) => {
            // The service and the update can both come here for one update.
            let told = last.change.filter(|_| last.version == VERSION);
            now.change = change.or(told);
        }
        Err(failure) => {
            let message = "murmur is updated, but its hotkeys are not".into();
            let why = format!("{}: {}", failure.message, failure.why);
            now.failure = Some(Failure {
                message,
                why,
                ..failure
            });
        }
    }
    now.is_settled = now.failure.is_none() || last.is_settled;
    now.write();
    Some(now)
}

fn bring_in_order(place: Place, was_settled: bool) -> Result<Option<String>, Failure> {
    let before = Settings::read()?.hotkeys;
    // Since then, keys like the old ones are a choice of the Human.
    if was_settled || !before.are_old() {
        if !place.needs_listener() {
            // For a new version of the lines that murmur writes.
            setup::apply(&before)?;
        }
        return Ok(None);
    }
    let after = Hotkeys::default();
    if let Some(taken) = taken(place, &after, true)? {
        return stay(place, &before, &taken).map(Some);
    }
    if place == Place::System {
        State::forget();
        setup::save(&after, true)?;
        // Nobody knows who has a key there before murmur asks for it.
        let failure = listener::wait(PATIENCE).and_then(|state| state.failure);
        if let Some(failure) = failure {
            return stay(
                place,
                &before,
                &format!("{}: {}", failure.message, failure.why),
            )
            .map(Some);
        }
    } else if place == Place::Portal {
        setup::save(&after, true)?;
    } else {
        setup::apply(&after)?;
    }
    let mut change = format!(
        "murmur has new keys: {} copies, {} pastes, {} adds, {} opens murmur. The old ones are \
         gone.",
        after.send_clipboard, after.history, after.add_files, after.window
    );
    if place == Place::Portal {
        change += " Your desktop may keep the old ones. Then change them in its settings.";
    }
    Ok(Some(change))
}

/// Never some of both sets, which nobody could remember.
fn stay(place: Place, before: &Hotkeys, taken: &str) -> Result<String, Failure> {
    if place.needs_listener() {
        setup::save(before, true)?;
    } else {
        setup::apply(before)?;
    }
    Ok(format!(
        "murmur has new keys, with Ctrl+Alt+Super. But {taken}. So the keys of murmur stay as \
         they were here. `murmur hotkeys` shows them."
    ))
}

/// When the desktop part starts: once for each version that was installed. A
/// program that was just built leaves the keys to the installed one.
pub(crate) fn when_new() {
    let is_installed = std::env::current_exe()
        .is_ok_and(|program| murmur_update::installed_files(&program).is_ok());
    if is_installed && Refreshed::read().version != VERSION {
        companion::again(&["hotkeys", "refresh"]);
    }
}
