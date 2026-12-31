//! `murmur hotkeys refresh`: brings the keys in order after an update, with
//! nobody there to answer. The update runs it, and the desktop part does so
//! when it starts as a new version, since not every update has a desktop.

use std::{fs, path::PathBuf};

use clap::ArgMatches;
use murmur_cli::exit;
use murmur_desktop::hotkeys::{Hotkeys, Place};
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use super::{installed_at, place, setup};
use crate::{Outcome, companion, settings::Settings};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What became of the keys at the last update.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Refreshed {
    version: String,
    /// What is new, for people.
    pub(crate) change: Option<String>,
    pub(crate) failure: Option<Failure>,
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

    /// The keys were set up since, so what failed then is over.
    pub(super) fn settle() {
        let last = Self::read();
        if last.failure.is_some() {
            let failure = None;
            Self { failure, ..last }.write();
        }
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
        now.write();
        return None;
    }
    match bring_in_order(place) {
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
    now.write();
    Some(now)
}

fn bring_in_order(place: Place) -> Result<Option<String>, Failure> {
    let before = Settings::read()?.hotkeys;
    let after = setup::complete(place, &before);
    if !place.needs_listener() {
        // Also for a new version of the lines that murmur writes.
        setup::apply(&before)?;
    } else if after != before {
        // Whoever waits for the keys notices the change.
        setup::save(&after, true)?;
    }
    Ok(added(&before, &after))
}

fn added(before: &Hotkeys, after: &Hotkeys) -> Option<String> {
    let new = after.also.iter().filter(|key| !before.also.contains(key));
    let new: Vec<_> = new.map(|(_, combo)| combo.to_string()).collect();
    (!new.is_empty()).then(|| {
        format!(
            "These keys now work as well: {}. Your own keys stay as they are.",
            new.join(", ")
        )
    })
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
