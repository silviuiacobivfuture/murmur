//! Looks for a new version of murmur once a day, and asks the Human once for all
//! of their machines. Nothing about the Human or this machine is sent: it reads
//! the same signed list that `murmur update` does.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{
    Failure, LogLevel, LogPart, MAX_RELEASE_NOTES, Release, UPDATE_LATER_MILLIS, Update,
    UpdateAnswer, UpdateNotice,
};
use serde::{Deserialize, Serialize};
use tokio::{
    sync::{Notify, oneshot},
    time::sleep,
};

use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    log::record,
    profile::Profile,
    versions::compare,
};

/// Finds out which release is the newest, and checks who signed it. It blocks.
pub type Checker = Arc<dyn Fn() -> Result<Release, Failure> + Send + Sync>;

const FILE: &str = "news.json";
/// After a look that failed, which happens whenever there is no network.
const RETRY: Duration = Duration::from_secs(60 * 60);

const SHORTEST: Duration = Duration::from_millis(10);

/// Belongs to this machine, whatever rooms it is in.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    off: bool,
    /// When the last look succeeded.
    checked: u64,
    release: Option<Release>,
}

#[derive(Default)]
pub(crate) struct State {
    kept: Mutex<Kept>,
    /// The setting changed.
    changed: Notify,
}

impl State {
    pub(crate) fn is_off(&self) -> bool {
        lock(&self.kept).off
    }

    /// The newest release that this machine found itself.
    fn release(&self) -> Option<Release> {
        let kept = lock(&self.kept);
        kept.release.clone().filter(|_| !kept.off)
    }

    /// What other machines are told: only that there is one.
    pub(crate) fn found(&self) -> Option<Release> {
        let release = self.release()?;
        Some(Release {
            version: release.version,
            notes: String::new(),
        })
    }

    pub(crate) fn load(&self, profile: &Profile) {
        // Damage here only means that it looks again.
        *lock(&self.kept) = profile.load(FILE).ok().flatten().unwrap_or_default();
    }
}

fn change<T>(house: &House, action: impl FnOnce(&mut Kept) -> T) -> Result<T, DaemonError> {
    let hub = &house.first().hub;
    let (done, new) = {
        let mut kept = lock(&hub.fleet.news.kept);
        let before = kept.clone();
        let done = action(&mut kept);
        (done, (*kept != before).then(|| kept.clone()))
    };
    let Some(new) = new else { return Ok(done) };
    let saved = tokio::task::block_in_place(|| Profile::open(&house.folder)?.save(FILE, &new));
    for room in house.rooms() {
        room.hub.changed();
    }
    saved.map(|()| done)
}

pub(crate) async fn run(house: Arc<House>) {
    let Some(checker) = house.news.clone() else {
        return;
    };
    let hub = house.first().hub.clone();
    let every = house.timing.news;
    let state = &hub.fleet.news;
    // The network is often not there yet right after the start.
    let mut pause = house.timing.look;
    loop {
        tokio::select! {
            () = sleep(pause) => {}
            () = state.changed.notified() => {}
        }
        let kept = lock(&state.kept).clone();
        let is_due = !kept.off && left(kept.checked, every, now()) == Duration::ZERO;
        // It fails whenever there is no network, which is nobody's problem.
        let failed = is_due && look(&house, &checker).await.is_err();
        let checked = lock(&state.kept).checked;
        pause = match failed || kept.off {
            true => RETRY.min(every),
            // The machine may sleep in between, and this clock with it.
            false => left(checked, every, now()).min(RETRY),
        };
        pause = pause.max(SHORTEST);
    }
}

/// How long until the next look. A clock that was set back does not delay it.
fn left(checked: u64, every: Duration, now: u64) -> Duration {
    match now.checked_sub(checked) {
        Some(passed) => every.saturating_sub(Duration::from_millis(passed)),
        None => Duration::ZERO,
    }
}

async fn look(house: &House, checker: &Checker) -> Result<Release, Failure> {
    let broken = |error: String| Failure::from(&DaemonError::Io(error));
    let checker = checker.clone();
    let (tell, told) = oneshot::channel();
    // Not one of the threads of tokio: murmur would not end before a slow server
    // answered.
    let look = move || drop(tell.send(checker()));
    let started = std::thread::Builder::new().spawn(look);
    started.map_err(|error| broken(error.to_string()))?;
    let checked = told.await.map_err(|error| broken(error.to_string()))?;
    let mut release = checked?;
    release.notes = plain(&release.notes);
    let found = release.clone();
    let before = change(house, |kept| {
        kept.checked = now();
        kept.release.replace(found).map(|before| before.version)
    })
    .map_err(|error| Failure::from(&error))?;
    let fleet = &house.first().hub.fleet;
    let is_newer = compare(&release.version, fleet.version()).is_gt();
    if is_newer && before.as_ref() != Some(&release.version) {
        let text = format!("murmur {} can be installed", release.version);
        fleet
            .journal
            .write(record(LogLevel::Info, LogPart::Update, text));
    }
    Ok(release)
}

/// Only text, and not too much of it.
fn plain(notes: &str) -> String {
    let notes = notes.trim().chars();
    let notes = notes.filter(|c| *c == '\n' || !c.is_control());
    notes.take(MAX_RELEASE_NOTES).collect()
}

/// Looks now, because the Human wants to know. `None` if this machine is up to
/// date.
pub(crate) async fn check(house: &House) -> Result<Option<Release>, Failure> {
    let checker = house.news.as_ref();
    let missing = DaemonError::UpdateStart("murmur does not update itself here".into());
    let checker = checker.ok_or_else(|| Failure::from(&missing))?;
    let release = look(house, checker).await?;
    let hub = &house.first().hub;
    let is_newer = compare(&release.version, hub.fleet.version()).is_gt();
    Ok(is_newer.then_some(release))
}

/// Turns the daily look on or off, on this machine.
pub(crate) fn set(house: &House, enabled: bool) -> Result<(), DaemonError> {
    change(house, |kept| kept.off = !enabled)?;
    house.first().hub.fleet.news.changed.notify_one();
    Ok(())
}

/// The question about a new version, or what the Human said to it. `None` while
/// all of their machines that can be asked have the newest one.
pub(crate) fn notice(hub: &Hub, engine: &Engine) -> Option<UpdateNotice> {
    if hub.fleet.news.is_off() {
        return None;
    }
    let own = engine.id();
    let machines = engine.machines().into_iter();
    let machines: Vec<_> = machines
        .filter(|(id, _)| engine.is_same_human(*id))
        .collect();
    // One that cannot reach the releases hears of them from the others.
    let told = machines.iter().filter(|(id, _)| *id != own);
    let told = told.filter_map(|(id, _)| hub.fleet.of(*id)?.release);
    let told = told.map(|release| Release {
        version: release.version,
        notes: String::new(),
    });
    let all = hub.fleet.news.release().into_iter().chain(told);
    // The own one comes first, and `max_by` prefers the last.
    let release = all.reduce(|best, one| match compare(&one.version, &best.version) {
        std::cmp::Ordering::Greater => one,
        _ => best,
    })?;
    let is_behind = |id: MachineId| {
        let (version, before) = match id == own {
            true => (Some(engine.own_version()), engine.own_version_before()),
            false => (engine.version_of(id), engine.version_before(id)),
        };
        version.is_some_and(|version| compare(version, &release.version).is_lt())
            // Somebody went back from just this one.
            && before != Some(&release.version)
    };
    let behind = machines.into_iter().filter(|(id, _)| is_behind(*id));
    let machines: Vec<_> = behind.map(|(_, name)| name).collect();
    if machines.is_empty() {
        return None;
    }
    let answer = engine.update_answer_to(&release.version);
    let answer = answer.and_then(|(answer, at)| match answer {
        UpdateAnswer::Later if now().saturating_sub(at.millis) >= UPDATE_LATER_MILLIS => None,
        answer => Some(answer),
    });
    Some(UpdateNotice {
        release,
        machines,
        answer,
    })
}

/// Whether some machine of this Human is being updated.
pub(crate) fn is_running(hub: &Hub, engine: &Engine) -> bool {
    let is_running = |id| {
        let facts = match id == engine.id() {
            true => Some(hub.fleet.own(engine)),
            false => hub.fleet.of(id),
        };
        facts.is_some_and(|facts| facts.update == Some(Update::Running))
    };
    let mut machines = engine.machines().into_iter();
    machines.any(|(id, _)| engine.is_same_human(id) && is_running(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_looks_once_a_day_whatever_happens_to_the_clock() {
        let day = Duration::from_secs(24 * 60 * 60);
        let now = 100 * day.as_millis() as u64;
        assert_eq!(left(0, day, now), Duration::ZERO);
        assert_eq!(left(now, day, now), day);
        assert_eq!(left(now - 1_000, day, now), day - Duration::from_secs(1));
        assert_eq!(left(now + 1, day, now), Duration::ZERO);
    }

    #[test]
    fn notes_are_plain_text_of_a_limited_length() {
        assert_eq!(plain(" a\u{1b}[31m\r\nb\t\n"), "a[31m\nb");
        let long = plain(&"ä".repeat(2 * MAX_RELEASE_NOTES));
        assert_eq!(long.chars().count(), MAX_RELEASE_NOTES);
    }
}
