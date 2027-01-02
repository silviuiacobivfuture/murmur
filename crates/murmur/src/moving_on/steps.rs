//! The steps themselves, in their order.

use std::time::{Duration, Instant};

use murmur_cli::Env;
use murmur_daemon::{MovingRecord, left_over};
use murmur_desktop::press::{self, Unpressed};
use murmur_proto::{Failure, MovedStep, StepState, UpdateStep};
use serde_json::Value;

use super::{Turn, VERSION};
use crate::{
    companion::older::{self, Standing},
    hotkeys, plugin as claude,
};

/// The daemon replaces an old desktop part in this time.
const PATIENCE: Duration = Duration::from_secs(15);

/// The desktop part comes before the keys, since on some desktops it waits for them. What the
/// Human did in between counts: each step looks at what is there now.
pub(super) fn run() -> Result<MovingRecord, Failure> {
    let mut turn = Turn::begin()?;
    turn.note(UpdateStep::Service, service())?;
    turn.note(UpdateStep::DesktopPart, desktop_part())?;
    // That one notes itself: it also runs alone, for an older murmur.
    hotkeys::refresh::refresh(&mut turn);
    turn.note(UpdateStep::PressKeys, press_keys())?;
    plugin(&mut turn)?;
    let windows = count(&turn.record, UpdateStep::Window);
    turn.note(UpdateStep::Window, windows)?;
    Ok(turn.record)
}

fn done(step: UpdateStep, said: &str) -> MovedStep {
    MovedStep::new(step, StepState::Done, said)
}

/// `None` where nothing starts murmur, or where there is no such service.
fn service() -> Option<MovedStep> {
    const STEP: UpdateStep = UpdateStep::Service;
    let mut env = Env::real();
    let state = env.service.state(env.system.as_mut()).ok()?;
    if !state.enabled {
        return None;
    }
    Some(if state.edited {
        MovedStep::new(
            STEP,
            StepState::Kept,
            "murmur left the service file as it is",
        )
        .because(
            "you changed it",
            "for the usual one, delete it and run `murmur service enable`",
        )
    } else if state.outdated {
        let said = "the service file names another place of murmur";
        MovedStep::new(STEP, StepState::Waits, said).because(
            "an older murmur can start at the next login",
            "run `murmur service restart`",
        )
    } else {
        done(STEP, "murmur starts by itself, with the new version")
    })
}

fn desktop_part() -> Option<MovedStep> {
    const STEP: UpdateStep = UpdateStep::DesktopPart;
    let begun = Instant::now();
    let mut standing = older::standing();
    while standing == Some(Standing::Leaves) && begun.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(250));
        standing = older::standing();
    }
    let why = match standing? {
        Standing::Current => return Some(done(STEP, "the new version shows them")),
        Standing::Leaves => "the desktop part of the version before did not end",
        Standing::Foreign => "a murmur in another place started the desktop part",
    };
    let said = "the version before shows them until the next login";
    Some(MovedStep::new(STEP, StepState::Login, said).because(why, "log out and in again"))
}

fn press_keys() -> Option<MovedStep> {
    const STEP: UpdateStep = UpdateStep::PressKeys;
    if !cfg!(target_os = "macos") || !hotkeys::are_installed() {
        return None;
    }
    if press::problem() != Some(Unpressed::NotAllowed) {
        return Some(done(STEP, "one press copies, and one press pastes"));
    }
    let said = "macOS does not let murmur press keys";
    Some(MovedStep::new(STEP, StepState::Waits, said).because(
        "so copy and paste need one key more, as in the version before",
        "switch murmur on in System Settings, Privacy & Security, Accessibility",
    ))
}

/// Of the plugin that murmur gave to Claude Code. `None` without one.
pub(crate) fn plugin_version() -> Option<String> {
    let folder = claude::folder();
    if !folder.exists() {
        return None;
    }
    let file = folder.join("murmur/.claude-plugin/plugin.json");
    let about = std::fs::read(file).unwrap_or_default();
    let about: Value = serde_json::from_slice(&about).unwrap_or_default();
    Some(about["version"].as_str().unwrap_or_default().to_owned())
}

fn plugin(turn: &mut Turn) -> Result<(), Failure> {
    const STEP: UpdateStep = UpdateStep::Plugin;
    let Some(version) = plugin_version() else {
        turn.note(STEP, None)?;
        return turn.note(UpdateStep::Claudes, None);
    };
    let is_done = turn
        .record
        .step(STEP)
        .is_some_and(|it| it.state == StepState::Done);
    if is_done && version == VERSION {
        return note_plugin(turn);
    }
    // The file is there before Claude Code took it, so the step counts and not the file.
    match claude::update() {
        Ok(_) => note_plugin(turn),
        Err(failure) => {
            let said = "Claude Code still has the plugin of the version before";
            let step = MovedStep::new(STEP, StepState::Failed, said);
            let why = format!("{}: {}", failure.message, failure.why);
            turn.note(STEP, Some(step.because(why, failure.fix)))
        }
    }
}

/// After it was installed.
pub(crate) fn note_plugin(turn: &mut Turn) -> Result<(), Failure> {
    let said = "Claude Code has the new plugin";
    turn.note(UpdateStep::Plugin, Some(done(UpdateStep::Plugin, said)))?;
    let claudes = count(&turn.record, UpdateStep::Claudes);
    turn.note(UpdateStep::Claudes, claudes)
}

/// The daemon counts them again and again. `None` if there were none.
fn count(record: &MovingRecord, kind: UpdateStep) -> Option<MovedStep> {
    let count = record.old.iter().filter(|one| one.step == kind).count();
    let was_there = record.step(kind).is_some();
    (count > 0 || was_there).then(|| left_over(kind, count))
}
