//! What this machine did by itself after an update, and what waits. The program does the steps
//! (`murmur moving-on`) and notes them in a file. The daemon reads it, tells the other machines
//! of the Human, writes the log, and knows which Claudes and windows of before still run.

use std::{
    fs::{self, File},
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_client::instances::{is_running, notes};
use murmur_engine::Engine;
use murmur_proto::{LogLevel, LogPart, LogRecord, MoveState, MoveStep, Moved, MovedStep};
use serde::{Deserialize, Serialize};
use tokio::{task::block_in_place, time::sleep};

use crate::{
    DaemonError,
    house::House,
    hub::lock,
    log::record,
    profile::{MOVING, MOVING_LOCK, MOVING_TOLD, Profile},
};

const EVERY: Duration = Duration::from_secs(10);
/// More than any real file has.
const MAX_STEPS: usize = 20;
const MAX_WORDS: usize = 400;

/// A program of the version before, which goes on with what it began with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldProgram {
    pub pid: u32,
    /// As `murmur_client::instances::started` says it.
    pub started: String,
    pub step: MoveStep,
}

/// What the program noted. Only it writes the file, while it holds the lock.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MovingRecord {
    #[serde(flatten)]
    pub moved: Moved,
    /// Tells this program from the same version that was installed before, as after a
    /// rollback and another update.
    pub installed: u64,
    pub old: Vec<OldProgram>,
    /// The keys are those of this version, or the Human chose others since. 0.8 knows nothing
    /// of it, and never writes this file.
    pub keys_settled: bool,
    /// The keys are being changed. If that was cut, half of them are no choice of the Human.
    pub keys_begun: bool,
}

impl MovingRecord {
    /// Nothing for a file that is missing or damaged: then all steps run again.
    pub fn read(folder: &Path) -> Self {
        let json = fs::read(folder.join(MOVING)).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    pub fn write(&self, folder: &Path) -> Result<(), DaemonError> {
        Profile::open(folder)?.save(MOVING, self)
    }

    /// Waits for another murmur that does the same now. Free again when it is dropped.
    pub fn lock(folder: &Path) -> std::io::Result<File> {
        fs::create_dir_all(folder)?;
        let mut options = File::options();
        let options = options.create(true).truncate(false).write(true);
        let file = options.open(folder.join(MOVING_LOCK))?;
        file.lock()?;
        Ok(file)
    }

    pub fn step(&self, step: MoveStep) -> Option<&MovedStep> {
        self.moved.steps.iter().find(|one| one.step == step)
    }

    /// `None` where the step is about nothing that is there.
    pub fn set(&mut self, step: MoveStep, now: Option<MovedStep>) {
        self.moved.steps.retain(|one| one.step != step);
        self.moved.steps.extend(now);
        self.moved.steps.sort_by_key(|one| one.step);
    }
}

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State(Mutex<Now>);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Now {
    moved: Option<Moved>,
    /// The sessions of Claudes from before the update.
    sessions: Vec<String>,
}

impl State {
    /// With those agents of this room that murmur can start again.
    pub(crate) fn facts(&self, engine: &Engine, can: impl Fn(&str) -> bool) -> Option<Moved> {
        let now = lock(&self.0).clone();
        let mut moved = now.moved?;
        let is_old = |session: &str| now.sessions.iter().any(|one| one == session);
        for step in &mut moved.steps {
            if step.step == MoveStep::Claudes && step.is_open() {
                step.agents = engine.agents_where(|session| is_old(session) && can(session));
            }
        }
        Some(moved)
    }
}

/// Follows the file, and what became of the programs in it.
pub(crate) async fn run(house: Arc<House>) {
    loop {
        block_in_place(|| look(&house));
        sleep(EVERY).await;
    }
}

fn look(house: &House) {
    let mut record = MovingRecord::read(&house.folder);
    let fleet = &house.first().hub.fleet;
    // What another version noted says nothing about this one, as after a rollback.
    if record.moved.version != fleet.version() {
        return;
    }
    record.moved.steps.truncate(MAX_STEPS);
    let old = std::mem::take(&mut record.old).into_iter();
    let old: Vec<_> = old
        .filter(|one| is_running(one.pid, &one.started) == Some(true))
        .collect();
    for kind in [MoveStep::Claudes, MoveStep::Window] {
        // Only if there were any at the update.
        if record.step(kind).is_some() {
            let left = old.iter().filter(|one| one.step == kind).count();
            record.set(kind, Some(left_over(kind, left)));
        }
    }
    let notes = notes(&house.socket).into_iter();
    let of_old = notes.filter(|(pid, _)| old.iter().any(|one| one.pid == *pid));
    let now = Now {
        sessions: of_old.map(|(_, note)| note.claude_session).collect(),
        moved: Some(record.moved),
    };
    if *lock(&fleet.moving.0) == now {
        return;
    }
    if let Some(moved) = &now.moved {
        tell(house, moved);
    }
    *lock(&fleet.moving.0) = now;
    for room in house.rooms() {
        room.hub.changed();
    }
}

/// How many programs of before still run, and what to do about them.
pub fn left_over(kind: MoveStep, count: usize) -> MovedStep {
    let is_window = kind == MoveStep::Window;
    let said = match (is_window, count) {
        (true, 0) => "No window of the version before is open".into(),
        (false, 0) => "All Claudes use the new version".into(),
        (true, 1) => "1 window of murmur is open from the version before".into(),
        (true, _) => format!("{count} windows of murmur are open from the version before"),
        (false, 1) => "1 Claude still uses the version of murmur before this one".into(),
        (false, _) => format!("{count} Claudes still use the version of murmur before this one"),
    };
    if count == 0 {
        return MovedStep::new(kind, MoveState::Done, said);
    }
    let (why, fix) = match is_window {
        true => (
            "a window that was open goes on with the version that it began with",
            "close the window and open murmur again",
        ),
        false => (
            "a Claude keeps the plugin that it began with",
            "close each one when it has nothing to do, and open it again",
        ),
    };
    MovedStep::new(kind, MoveState::Waits, said).because(why, fix)
}

type Told = (String, Vec<(MoveStep, MoveState, String)>);

/// One line in the log for each step, and not again at each start of the daemon.
fn tell(house: &House, moved: &Moved) {
    let Ok(profile) = Profile::open(&house.folder) else {
        return;
    };
    let told = profile.load::<Told>(MOVING_TOLD).ok().flatten();
    let (version, told) = told.unwrap_or_default();
    let is_same_version = version == moved.version;
    let now = moved.steps.iter().map(|one| {
        // How many are left changes again and again.
        let counts = matches!(one.step, MoveStep::Claudes | MoveStep::Window);
        let said = if counts {
            String::new()
        } else {
            cut(&one.said)
        };
        (one.step, one.state, said)
    });
    let now: Vec<_> = now.collect();
    for (step, key) in moved.steps.iter().zip(&now) {
        if !(is_same_version && told.contains(key)) {
            let line = line(step);
            house.first().hub.fleet.journal.write(line);
        }
    }
    let _ = profile.save(MOVING_TOLD, &(moved.version.clone(), now));
}

fn line(step: &MovedStep) -> LogRecord {
    let level = match step.state {
        MoveState::Failed => LogLevel::Warning,
        _ => LogLevel::Info,
    };
    let text = format!(
        "After the update, {}: {}",
        step.step.title(),
        cut(&step.said)
    );
    LogRecord {
        why: cut(&step.why),
        fix: cut(&step.fix),
        ..record(level, LogPart::Update, text)
    }
}

/// Programs of the system can be in these words.
fn cut(words: &str) -> String {
    let words = words.chars().filter(|c| !c.is_control());
    words.take(MAX_WORDS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_of_another_form_runs_all_steps_again() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(MovingRecord::read(folder.path()), MovingRecord::default());
        let mut record = MovingRecord {
            keys_settled: true,
            ..MovingRecord::default()
        };
        for step in [MoveStep::Plugin, MoveStep::Service, MoveStep::Plugin] {
            record.set(step, Some(MovedStep::new(step, MoveState::Done, "x")));
        }
        record.write(folder.path()).unwrap();
        let read = MovingRecord::read(folder.path());
        assert_eq!(read, record);
        let order: Vec<_> = read.moved.steps.iter().map(|one| one.step).collect();
        assert_eq!(order, [MoveStep::Service, MoveStep::Plugin]);
        fs::write(folder.path().join(MOVING), "{").unwrap();
        assert_eq!(MovingRecord::read(folder.path()), MovingRecord::default());
    }

    #[test]
    fn what_is_left_is_counted_in_good_words() {
        let said = |kind, count| left_over(kind, count).said;
        let end = "the version of murmur before this one";
        assert_eq!(
            said(MoveStep::Claudes, 1),
            format!("1 Claude still uses {end}")
        );
        assert_eq!(
            said(MoveStep::Claudes, 2),
            format!("2 Claudes still use {end}")
        );
        assert!(said(MoveStep::Window, 1).starts_with("1 window of murmur is open"));
        assert!(!left_over(MoveStep::Claudes, 0).is_open());
    }

    #[test]
    fn words_of_other_programs_are_one_short_line() {
        let long = format!("a\nb\x1b[1m{}", "x".repeat(900));
        assert!(!cut(&long).contains(['\n', '\x1b']));
        assert_eq!(cut(&long).chars().count(), MAX_WORDS);
    }
}
