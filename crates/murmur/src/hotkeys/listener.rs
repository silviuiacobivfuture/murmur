//! Where the system tells only running programs about their hotkeys, `murmur
//! keys` waits for them. The desktop part starts it, and starts it again after
//! the hotkeys were changed.

use std::{
    fs,
    io::Read,
    path::PathBuf,
    process::Stdio,
    time::{Duration, Instant, SystemTime},
};

use clap::ArgMatches;
use murmur_cli::exit;
#[cfg(target_os = "linux")]
use murmur_desktop::hotkeys::Place;
use murmur_desktop::hotkeys::{Action, native};
use murmur_proto::Failure;
use serde::{Deserialize, Serialize};

use super::place;
use crate::{Outcome, companion, failure, settings::Settings, start_again};

const LOOK: Duration = Duration::from_secs(2);
/// After this long without a change, hotkeys that failed are tried again.
const RETRY: Duration = Duration::from_secs(5 * 60);

/// What became of the hotkeys, for `murmur hotkeys`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct State {
    pub(super) failure: Option<Failure>,
    /// What the desktop calls the keys, if it chose others.
    pub(super) keys: Vec<(Action, String)>,
    /// Of the second set, those that another program has.
    #[serde(default)]
    pub(super) missing: Vec<Action>,
}

fn state_file() -> PathBuf {
    murmur_cli::data_folder().join("hotkeys.json")
}

impl State {
    pub(super) fn read() -> Option<Self> {
        serde_json::from_slice(&fs::read(state_file()).ok()?).ok()
    }

    pub(super) fn forget() {
        // If it stays, it is replaced soon.
        let _ = fs::remove_file(state_file());
    }

    fn write(&self) {
        // Only for display, so a failure changes nothing.
        let json = serde_json::to_vec(self).unwrap_or_default();
        let _ = fs::write(state_file(), json);
    }
}

/// Waits until the listener has said how it went.
pub(super) fn wait(patience: Duration) -> Option<State> {
    let begun = Instant::now();
    while begun.elapsed() < patience {
        if let Some(state) = State::read() {
            return Some(state);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    None
}

/// When the settings last changed.
fn version() -> Option<SystemTime> {
    fs::metadata(crate::settings::path()).ok()?.modified().ok()
}

/// Runs the listener whenever hotkeys are wanted that need one.
pub(crate) async fn keep() {
    if !place().needs_listener() {
        return;
    }
    loop {
        if !Settings::load().listen {
            tokio::time::sleep(LOOK).await;
            continue;
        }
        let before = version();
        let Ok(mut process) = start_again("keys") else {
            return;
        };
        // It ends when this one does, however that happens.
        process.stdin(Stdio::piped());
        let ended = tokio::process::Command::from(process)
            .kill_on_drop(true)
            .spawn();
        let worked = match ended {
            Ok(mut listener) => {
                // Taken, or waiting would close it.
                let input = listener.stdin.take();
                let ended = listener.wait().await;
                drop(input);
                ended.is_ok_and(|status| status.success())
            }
            Err(_) => false,
        };
        let begun = Instant::now();
        while !worked && version() == before && begun.elapsed() < RETRY {
            tokio::time::sleep(LOOK).await;
        }
    }
}

/// `murmur keys`
pub(crate) async fn run(_: ArgMatches) -> Outcome {
    std::thread::spawn(|| {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        std::process::exit(exit::OK.into());
    });
    let settings = Settings::read()?;
    let before = version();
    let pressed = |action: Action| {
        let arguments: Vec<_> = action.arguments().split(' ').collect();
        companion::again(&arguments);
    };
    let ready = |keys, missing| {
        let state = State {
            failure: None,
            keys,
            missing,
        };
        state.write();
    };
    let listened = tokio::task::block_in_place(|| match place() {
        #[cfg(target_os = "linux")]
        Place::Portal => {
            // A change ends it, since the desktop is asked only once.
            std::thread::spawn(move || {
                while version() == before {
                    std::thread::sleep(LOOK);
                }
                std::process::exit(exit::OK.into());
            });
            super::entry::write();
            murmur_desktop::hotkeys::portal::listen(
                &settings.hotkeys,
                |keys| ready(keys, Vec::new()),
                pressed,
            )
        }
        _ => native::listen(
            &settings.hotkeys,
            |missing| ready(Vec::new(), missing),
            pressed,
            || version() == before,
        ),
    });
    let Err(error) = listened else {
        return Ok(exit::OK);
    };
    let failure = failure(&error);
    let state = State {
        failure: Some(failure.clone()),
        ..State::default()
    };
    state.write();
    companion::show_problem(failure);
    Ok(exit::FAILED)
}
