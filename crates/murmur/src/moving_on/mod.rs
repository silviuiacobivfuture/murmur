//! `murmur moving-on`: brings everything on this machine that is outside of the program to this
//! version, with nobody there to answer. An older murmur that installs this one runs only the
//! parts it knows (`murmur hotkeys refresh` and `murmur plugin install`), so the new daemon and
//! the new desktop part run it as well.
//!
//! - Each step looks first, and changes nothing that is already right. So all of them can run
//!   again, also after one was cut in the middle.
//! - One murmur does them at a time. What is done is in `moving-on.json`, which the daemon reads
//!   and tells the other machines.
//! - What the Human changed stays. The step then says so, and how to get the usual one.
//!
//! To add one: a `UpdateStep`, a line in `steps::run`, and its entry in `stored`.

pub(crate) mod steps;
#[cfg(test)]
mod stored;

use std::{
    fs::File,
    path::PathBuf,
    process::Stdio,
    time::{Duration, Instant, UNIX_EPOCH},
};

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_cli::exit;
use murmur_client::instances::{is_running, notes, started};
use murmur_daemon::{MovingRecord, OldProgram};
use murmur_proto::{Failure, MovedStep, StepState, UpdateStep};
use murmur_update::UpdateError;

use crate::{Outcome, companion, failure, hotkeys::refresh::Refreshed, start_again};

pub(crate) const NAME: &str = "moving-on";
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// The daemon may have to answer first, and an older murmur may do a part itself.
const START: Duration = Duration::from_secs(5);
const LOOK: Duration = Duration::from_secs(60);
/// So often what failed or waits is tried again.
const AGAIN: Duration = Duration::from_secs(30 * 60);

pub fn command() -> Command {
    let by_itself = Arg::new("by-itself").long("by-itself");
    Command::new(NAME)
        .hide(true)
        .arg(by_itself.action(ArgAction::SetTrue))
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let record = tokio::task::block_in_place(steps::run)?;
    if json {
        // For the update, which tells it in its own words. Keys print lines before this one.
        println!(
            "{}",
            serde_json::to_string(&record.moved).unwrap_or_default()
        );
    } else if matches.get_flag("by-itself") {
        tell().await?;
    } else {
        for step in &record.moved.steps {
            println!("{}", in_words(step));
        }
    }
    let has_failed = |step: &MovedStep| step.state == StepState::Failed;
    Ok(match record.moved.steps.iter().any(has_failed) {
        true => exit::FAILED,
        false => exit::OK,
    })
}

/// One line for a terminal.
pub(crate) fn in_words(step: &MovedStep) -> String {
    let mut line = format!(
        "{}: {}.",
        step.step.title(),
        step.said.trim_end_matches('.')
    );
    if !step.why.is_empty() {
        line += &format!(" Reason: {}.", step.why.trim_end_matches('.'));
    }
    if !step.fix.is_empty() {
        line += &format!(" What to do: {}.", step.fix.trim_end_matches('.'));
    }
    line
}

/// One notice for each update, with the old and the new keys and what waits for the Human.
async fn tell() -> Result<(), Failure> {
    let said: Result<_, Failure> = tokio::task::block_in_place(|| {
        let mut turn = Turn::begin()?;
        if std::mem::replace(&mut turn.record.told, true) {
            return Ok(None);
        }
        turn.write()?;
        Ok(news(&turn.record, Refreshed::read().change))
    });
    if let Some(said) = said? {
        companion::tell_if_wanted("murmur is updated", |_| said.clone()).await;
    }
    Ok(())
}

fn news(record: &MovingRecord, keys: Option<String>) -> Option<String> {
    let mut parts: Vec<_> = keys.into_iter().collect();
    // The notice about the keys says this one.
    let waits = record.moved.open().filter(|it| it.step != UpdateStep::Keys);
    let waits: Vec<_> = waits.map(|step| step.said.as_str()).collect();
    // The setup says it at the first installation.
    if !waits.is_empty() && record.moved.before.is_some() {
        let waits = waits.join(". ");
        parts.push(format!("{waits}. See Machines, or run `murmur machines`."));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The record of this version, while no other murmur changes it.
pub(crate) struct Turn {
    folder: PathBuf,
    pub(crate) record: MovingRecord,
    _lock: File,
}

impl Turn {
    /// Waits for another murmur that is at it.
    pub(crate) fn begin() -> Result<Self, Failure> {
        let folder = murmur_cli::data_folder();
        let lock = MovingRecord::lock(&folder).map_err(|error| Failure {
            code: "update.waits".into(),
            message: format!("{} could not be used", folder.display()),
            why: error.to_string(),
            fix: "check the folder's permissions and free space".into(),
        })?;
        let mut turn = Self {
            record: MovingRecord::read(&folder),
            folder,
            _lock: lock,
        };
        if !is_of_this(&turn.record) {
            turn.record = fresh(std::mem::take(&mut turn.record));
            turn.write()?;
        }
        Ok(turn)
    }

    pub(crate) fn write(&self) -> Result<(), Failure> {
        let written = self.record.write(&self.folder);
        written.map_err(|error| failure(&error))
    }

    /// Written after each step, so that a cut loses at most one.
    pub(crate) fn note(&mut self, kind: UpdateStep, now: Option<MovedStep>) -> Result<(), Failure> {
        self.record.set(kind, now);
        self.write()
    }
}

/// The Human set the keys themselves, so each later version leaves them.
pub(crate) fn keys_are_chosen() {
    let folder = murmur_cli::data_folder();
    // If it is taken, it is most likely by the steps that called this.
    let Ok(Some(_lock)) = MovingRecord::try_lock(&folder) else {
        return;
    };
    let mut record = MovingRecord::read(&folder);
    record.keys_settled = true;
    record.keys_begun = false;
    if record.step(UpdateStep::Keys).is_some() {
        let said = "the keys are as you set them";
        let now = MovedStep::new(UpdateStep::Keys, StepState::Done, said);
        record.set(UpdateStep::Keys, Some(now));
    }
    // Without it, the next update asks the other file, which says the same.
    let _ = record.write(&folder);
}

fn is_of_this(record: &MovingRecord) -> bool {
    record.moved.version == VERSION && record.installed == installed()
}

/// When the file of this program was put there.
fn installed() -> u64 {
    let about = std::env::current_exe().and_then(std::fs::metadata);
    let at = about.and_then(|about| about.modified()).ok();
    let since = at.and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    since.map_or(0, |since| since.as_secs())
}

/// The first look of this version: who still uses the one before it.
fn fresh(last: MovingRecord) -> MovingRecord {
    // 0.8 and older noted it only with the keys. The daemon may know it as well.
    let all = [last.moved.version, Refreshed::read().version];
    let before = all.into_iter().find(|it| !it.is_empty() && it != VERSION);
    let mut old = last.old;
    old.retain(|one| is_running(one.pid, &one.started) == Some(true));
    if steps::plugin_version().is_some_and(|version| version != VERSION) {
        let claudes = notes(&murmur_client::default_path()).into_iter();
        note_old(&mut old, UpdateStep::Claudes, claudes.map(|(pid, _)| pid));
    }
    note_old(&mut old, UpdateStep::Window, companion::older::windows());
    let mut record = MovingRecord {
        installed: installed(),
        old,
        keys_settled: last.keys_settled,
        keys_begun: last.keys_begun,
        ..MovingRecord::default()
    };
    record.moved.version = VERSION.into();
    record.moved.before = before;
    record
}

fn note_old(old: &mut Vec<OldProgram>, step: UpdateStep, pids: impl IntoIterator<Item = u32>) {
    for pid in pids {
        if old.iter().any(|one| one.pid == pid) {
            continue;
        }
        if let Some(started) = started(pid) {
            old.push(OldProgram { pid, started, step });
        }
    }
}

/// A program that was just built leaves everything to the installed one.
fn is_built() -> bool {
    let Ok(program) = std::env::current_exe() else {
        return true;
    };
    let files = murmur_update::installed_files(&program);
    matches!(files, Err(UpdateError::BuildFolder(_)))
}

/// Whether something is left that can come right without the Human saying so here.
fn is_open(record: &MovingRecord) -> bool {
    let mut steps = record.moved.steps.iter();
    !is_of_this(record)
        || steps.any(|one| {
            let counts = matches!(one.step, UpdateStep::Claudes | UpdateStep::Window);
            !counts && !matches!(one.state, StepState::Done | StepState::Kept)
        })
}

/// When the desktop part starts, as at each login.
pub(crate) fn when_new() {
    let record = MovingRecord::read(&murmur_cli::data_folder());
    // The steps may have run while there was no desktop.
    let are_keys_new = Refreshed::read().version == VERSION;
    if !is_built() && (is_open(&record) || !are_keys_new) {
        companion::again(&[NAME, "--by-itself"]);
    }
}

/// Beside the daemon, also where nobody logs in. `desktop`: what there is to know about it.
pub(crate) async fn keep<F>(desktop: impl Fn() -> F)
where
    F: Future<Output = Option<Vec<(String, String)>>>,
{
    if is_built() {
        return;
    }
    tokio::time::sleep(START).await;
    let mut last: Option<Instant> = None;
    loop {
        let record = MovingRecord::read(&murmur_cli::data_folder());
        let is_time = last.is_none_or(|last| last.elapsed() >= AGAIN);
        if !is_of_this(&record) || (is_time && is_open(&record)) {
            last = Some(Instant::now());
            let desktop = desktop().await.unwrap_or_default();
            if let Ok(mut process) = start_again(NAME) {
                process.arg("--by-itself").envs(desktop);
                process.stdin(Stdio::null());
                let _ = tokio::process::Command::from(process)
                    .kill_on_drop(true)
                    .status()
                    .await;
            }
        }
        tokio::time::sleep(LOOK).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(steps: Vec<MovedStep>) -> MovingRecord {
        let mut record = MovingRecord {
            installed: installed(),
            ..MovingRecord::default()
        };
        record.moved.version = VERSION.into();
        record.moved.steps = steps;
        record
    }

    #[test]
    fn steps_run_again_while_one_of_them_can_still_come_right() {
        let of = |step, state| is_open(&record(vec![MovedStep::new(step, state, "x")]));
        assert!(!is_open(&record(Vec::new())));
        for state in [StepState::Done, StepState::Kept] {
            assert!(!of(UpdateStep::Keys, state));
        }
        for state in [StepState::Login, StepState::Waits, StepState::Failed] {
            assert!(of(UpdateStep::Plugin, state));
            assert!(!of(UpdateStep::Claudes, state), "the daemon counts them");
        }
        // Another version, and the same one after a rollback.
        assert!(is_open(&MovingRecord::default()));
        let mut other = record(Vec::new());
        other.installed += 1;
        assert!(is_open(&other));
    }

    #[test]
    fn one_notice_says_the_keys_and_what_waits() {
        let waits = MovedStep::new(UpdateStep::Claudes, StepState::Waits, "2 Claudes wait");
        let keys = MovedStep::new(UpdateStep::Keys, StepState::Failed, "no keys");
        assert_eq!(news(&record(vec![keys]), None), None);
        let mut updated = record(vec![waits]);
        assert_eq!(news(&updated, None), None, "it was installed just now");
        updated.moved.before = Some("0.8.1".into());
        let said = news(&updated, Some("New keys.".into())).unwrap();
        assert!(said.starts_with("New keys. 2 Claudes wait. "), "{said}");
    }

    #[test]
    fn a_line_says_what_why_and_what_to_do() {
        let step = MovedStep::new(UpdateStep::Plugin, StepState::Failed, "It is old");
        let step = step.because("no claude.", "install it");
        assert_eq!(
            in_words(&step),
            "Claude Code plugin: It is old. Reason: no claude. What to do: install it."
        );
    }
}
