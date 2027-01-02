//! How the machines of the Human are, and who reaches whom. Each one tells the others in
//! the group of the own machines, so they know the last of it when it dies.

mod away;
mod end;
mod judge;
mod look;
mod past;
mod reach;

use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

use murmur_core::{Label, MachineId};
use murmur_machine::Meter;
use murmur_proto::{Gone, LogRecord, Packed, Reached, Signs, SignsTold};
use tokio::{
    sync::watch,
    task::block_in_place,
    time::{sleep, timeout},
};

pub use self::end::note_failures;
pub(crate) use self::{
    away::{Missing, missing, why},
    end::{explain as explain_end, failed_at, is_shutdown},
    look::look,
    reach::table,
};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, lock, now},
    log::{OFF, STARTED, STOPPED},
    no_answer, own, versions,
};

const EVERY: Duration = Duration::from_secs(30);
/// While something is near its limit, since the end may be near too.
const TIGHT: Duration = Duration::from_secs(5);
/// Between two times that the last day is written down.
const SAVE: Duration = Duration::from_secs(10 * 60);
/// Links change in groups.
const CALM: Duration = Duration::from_millis(300);
/// How long a machine can take to stop after it said so.
const STOPPING: u64 = 10_000;
/// The last ten minutes, at one look in `EVERY`. Fewer minutes while it is tight.
const KEPT: usize = 20;
/// What a machine says is as new as this, or it says nothing any more.
const FRESH: u64 = 90_000;
/// More than a Human has machines.
const MAX_REACHES: usize = 200;
const MAX_CODE: usize = 40;
/// Signs are small. Somebody who sends more is not understood.
const MAX_BYTES: usize = 64 * 1024;

/// What another machine said.
#[derive(Default)]
struct Other {
    /// By the clock here.
    at: u64,
    recent: VecDeque<(u64, Signs)>,
    reaches: Vec<Reached>,
    /// With the moment by its own clock.
    goodbye: Option<(u64, Gone)>,
}

/// A machine that is gone.
struct Away {
    since: u64,
    /// When somebody last looked for the cause.
    judged: u64,
    cause: Gone,
    is_recorded: bool,
}

pub(crate) struct State {
    others: Mutex<BTreeMap<MachineId, Other>>,
    own: Mutex<SignsTold>,
    past: Mutex<past::Past>,
    /// Goes up with each look at this machine.
    pub(crate) news: watch::Sender<u64>,
    away: Mutex<BTreeMap<MachineId, Away>>,
    tails: reach::Tails,
    began: OnceLock<Instant>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            others: Mutex::default(),
            own: Mutex::default(),
            past: Mutex::default(),
            news: watch::Sender::new(0),
            away: Mutex::default(),
            tails: reach::Tails::default(),
            began: OnceLock::new(),
        }
    }
}

impl State {
    /// What this machine tells the others about itself now.
    pub(crate) fn told(&self) -> SignsTold {
        lock(&self.own).clone()
    }
}

/// Follows the machines, and the agents on them.
pub(crate) async fn run(house: Arc<House>) {
    tokio::join!(follow(house.clone()), no_answer::run(house));
}

async fn follow(house: Arc<House>) {
    let fleet = house.first().hub.fleet.clone();
    let state = &fleet.vitals;
    let _ = state.began.set(Instant::now());
    let mut meter = block_in_place(Meter::default);
    let mut changes = fleet.changes.subscribe();
    let folder = fleet.journal.folder().to_owned();
    *lock(&state.past) = block_in_place(|| past::Past::open(&folder, now()));
    let mut saved = Instant::now();
    loop {
        let signs = block_in_place(|| meter.signs(now()));
        let pause = if signs.is_tight() { TIGHT } else { EVERY };
        {
            let mut past = lock(&state.past);
            past.add(own_id(&house), signs.at, &signs);
            past.forget(signs.at);
        }
        if let Some(group) = house.own.group() {
            {
                let gone = machines(&group).into_iter().map(|(id, _)| id);
                let gone: Vec<_> = gone.filter(|id| !is_there(&group, *id)).collect();
                let mut past = lock(&state.past);
                gone.into_iter().for_each(|id| past.add_away(id, now()));
            }
            state.tails.look(&group).await;
            let reaches = reach::own(&group);
            *lock(&state.own) = SignsTold { signs, reaches };
            state.news.send_modify(|count| *count += 1);
        }
        if saved.elapsed() > SAVE {
            saved = Instant::now();
            block_in_place(|| keep(&house));
        }
        let next = Instant::now() + pause;
        loop {
            changes.borrow_and_update();
            let due = match house.own.group() {
                Some(group) => away::look(&house, &group),
                None => EVERY,
            };
            let left = next.saturating_duration_since(Instant::now());
            match timeout(left.min(due), changes.changed()).await {
                Ok(Ok(())) => sleep(CALM).await,
                Ok(Err(_)) => return,
                Err(_) if due < left => {}
                Err(_) => break,
            }
        }
    }
}

/// As the group calls this machine, if there is one.
fn own_id(house: &House) -> MachineId {
    let group = house.own.group();
    group.map_or_else(|| house.first().hub.key.id(), |group| group.key.id())
}

/// Writes the last day down, for the next start. Without it only the lines on the screens
/// begin later, so a problem is no reason to say anything.
pub(crate) fn keep(house: &House) {
    let fleet = &house.first().hub.fleet;
    let _ = lock(&fleet.vitals.past).save(fleet.journal.folder());
}

/// What to tell a machine now. `None` for one that may not know or would not understand it.
pub(crate) fn for_peer(hub: &Hub, peer: MachineId) -> Option<Packed<SignsTold>> {
    if !own::is_or_will_be_place(hub) {
        return None;
    }
    let is_same =
        hub.with(|active| Ok::<_, DaemonError>(versions::is_sure(hub, &active.engine, peer)));
    let told = lock(&hub.fleet.vitals.own).clone();
    (is_same.ok()? && told.signs.at > 0).then(|| Packed::new(&told).ok())?
}

/// Another machine told how it is. It speaks only for itself, whatever it says of others.
pub(crate) fn heard(hub: &Hub, peer: MachineId, told: &Packed<SignsTold>) {
    if !own::is_or_will_be_place(hub) || told.as_str().len() > MAX_BYTES {
        return;
    }
    let Ok(told) = told.read() else { return };
    lock(&hub.fleet.vitals.past).add(peer, now(), &told.signs);
    let mut others = lock(&hub.fleet.vitals.others);
    let other = others.entry(peer).or_default();
    other.at = now();
    // What it told while it stopped can come after its goodbye, and be newer.
    other
        .goodbye
        .take_if(|(at, _)| at.saturating_add(STOPPING) < told.signs.at);
    other.recent.push_back((other.at, told.signs));
    while other.recent.len() > KEPT {
        other.recent.pop_front();
    }
    other.reaches = told.reaches;
    other.reaches.truncate(MAX_REACHES);
    for reached in &mut other.reaches {
        let is_plain = |c: &char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_');
        reached.code = reached
            .code
            .chars()
            .filter(is_plain)
            .take(MAX_CODE)
            .collect();
    }
}

/// Another machine says in its records that it stops. It sends old ones again after each
/// connection, so only a new one counts.
pub(crate) fn said(hub: &Hub, peer: MachineId, record: &LogRecord) {
    const NEW: u64 = 30_000;
    let goodbye = match record.about.as_str() {
        OFF => Gone::SwitchedOff,
        STOPPED => Gone::Stopped,
        STARTED => {
            let mut others = lock(&hub.fleet.vitals.others);
            if let Some(other) = others.get_mut(&peer) {
                other.goodbye.take_if(|(at, _)| *at <= record.at);
            }
            return;
        }
        _ => return,
    };
    let ahead = lock(&hub.links).get(&peer).and_then(|link| link.ahead());
    let at = record.at.saturating_add_signed(-ahead.unwrap_or(0));
    if now().abs_diff(at) < NEW {
        let mut others = lock(&hub.fleet.vitals.others);
        others.entry(peer).or_default().goodbye = Some((record.at, goodbye));
        drop(others);
        // It can come after the connection ended, when another cause was found already.
        if let Some(away) = lock(&hub.fleet.vitals.away).get_mut(&peer) {
            away.judged = 0;
        }
        hub.changed();
    }
}

/// The other machines of the Human, as the group calls them.
fn machines(group: &Hub) -> Vec<(MachineId, Label)> {
    let machines = group.with(|active| {
        let own = active.engine.id();
        let mut all = active.engine.machines();
        all.retain(|(id, _)| *id != own);
        Ok::<_, DaemonError>(all)
    });
    machines.unwrap_or_default()
}

fn is_there(group: &Hub, machine: MachineId) -> bool {
    let links = lock(&group.links);
    links.get(&machine).is_some_and(|link| link.greeted)
}
