//! Follows the agents of each room, and says why one does not answer: one line in its chat
//! and one record in the log. Nothing of it is stored. Each machine finds it out itself,
//! from what it knows anyway.

mod judge;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_core::{Address, MachineId};
use murmur_engine::{Engine, Waiting};
use murmur_proto::{Cause, Event, LogLevel, LogPart, LogRecord, NoAnswer, YOU};
use tokio::time::{sleep, timeout};

use self::judge::{Machine, News, Seen};
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    log::record,
    tasks::turns,
    vitals::{self, Missing},
};

const CALM: Duration = Duration::from_millis(300);
/// Who waits, at most. The line names a few and counts the others.
const MAX_WAITS: usize = 20;

#[derive(Default)]
struct Room {
    /// It was looked at before. What was so at the start was written down earlier.
    is_known: bool,
    agents: BTreeMap<Address, NoAnswer>,
    /// The agents here, to notice new ones.
    here: BTreeSet<Address>,
}

/// By the key of this machine in each room.
#[derive(Default)]
pub(crate) struct State(Mutex<HashMap<MachineId, Room>>);

impl State {
    /// For the status of a room.
    pub(crate) fn of(&self, hub: &Hub) -> Vec<NoAnswer> {
        let rooms = lock(&self.0);
        let room = rooms.get(&hub.key.id());
        room.map_or_else(Vec::new, |room| room.agents.values().cloned().collect())
    }
}

pub(crate) async fn run(house: Arc<House>) {
    let mut changes = house.first().hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        for room in house.rooms() {
            if let Err(error) = look(&house, &room.hub)
                && room.hub.is_in_room()
            {
                room.hub.problem(&error);
            }
        }
        match timeout(house.timing.look, changes.changed()).await {
            Ok(Err(_)) => return,
            Ok(Ok(())) => sleep(CALM).await,
            Err(_) => {}
        }
    }
}

/// Another machine of the room, with whether the group writes down that it is gone.
type Others = BTreeMap<MachineId, (Machine, bool)>;

/// Before the room is locked, since the group may be needed too.
fn others(house: &House, hub: &Hub) -> Result<Others, DaemonError> {
    let machines = hub.with(|active| {
        let own = active.engine.id();
        let all = active.engine.machines().into_iter();
        Ok::<_, DaemonError>(
            all.map(|(id, _)| id)
                .filter(|id| *id != own)
                .collect::<Vec<_>>(),
        )
    })?;
    let of = |id: MachineId| {
        if lock(&hub.links).contains_key(&id) {
            return (Machine::There, true);
        }
        match vitals::missing(house, hub, id) {
            Missing::Soon => (Machine::Unsure, true),
            Missing::Away(gone, since, is_told) => (Machine::Gone(gone, since), is_told),
        }
    };
    Ok(machines.into_iter().map(|id| (id, of(id))).collect())
}

fn look(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let mut others = others(house, hub)?;
    let (records, is_changed) = hub.with(|active| {
        let engine = &active.engine;
        let own = engine.id();
        let mut rooms = lock(&hub.fleet.no_answers.0);
        let room = rooms.entry(own).or_default();
        let before = room.agents.clone();
        let asking = asking(active);
        let waiting = engine.waiting();
        let mut records = Vec::new();
        let mut agents = BTreeMap::new();
        for (id, name) in engine.machines() {
            let (machine, mut is_told) = match id == own {
                true => (Machine::There, true),
                false => others.remove(&id).unwrap_or((Machine::Unsure, true)),
            };
            let (infos, turns) = match id == own {
                true => (engine.agents(), turns::own(engine)),
                false => {
                    let facts = hub.fleet.of(id).unwrap_or_default();
                    (engine.agents_on(id), facts.turns)
                }
            };
            let is_own_human = engine.is_same_human(id);
            let human = (!is_own_human).then(|| engine.human_name(engine.human_of(id)));
            for info in infos {
                let agent = Address {
                    agent: info.name.clone(),
                    machine: name.clone(),
                };
                let is_to = |one: &&Waiting| one.machine == id && one.to.agent == agent.agent;
                let waits: Vec<_> = waiting.iter().filter(is_to).collect();
                let judged = judge::judge(&Seen {
                    machine: machine.clone(),
                    status: info.status,
                    since: info.since,
                    last: turns.get(&info.name).cloned(),
                    is_asking: asking.contains(&agent),
                    waits: waits.iter().map(|one| (one.state, one.since)).collect(),
                    human: human.clone().flatten(),
                    now: now(),
                });
                let old = before.get(&agent).cloned();
                let (next, news) = judge::step(old, judged, &agent, now());
                let Some(mut next) = next else { continue };
                if next.over.is_none() {
                    next.waits = names(&waits);
                }
                let is_written = match next.cause {
                    // One record for the machine, and not one for each of its agents.
                    Cause::Machine(_) => {
                        let is_first = !is_told;
                        is_told |= news != News::None;
                        is_first
                    }
                    _ => id == own,
                };
                // What was so at the start was written down before it.
                if room.is_known && is_written && next.since > 0 {
                    records.extend(told(&next, &news));
                }
                agents.insert(agent, next);
            }
        }
        records.extend(room.meet(here(engine)));
        room.agents = agents;
        Ok::<_, DaemonError>((records, room.agents != before))
    })?;
    for record in records {
        hub.log(record);
    }
    if is_changed {
        hub.changed();
    }
    Ok(())
}

fn here(engine: &Engine) -> BTreeSet<Address> {
    let Some(machine) = engine.last_name(engine.id()) else {
        return BTreeSet::new();
    };
    let all = engine.agents().into_iter().map(|one| Address {
        agent: one.name,
        machine: machine.clone(),
    });
    all.collect()
}

impl Room {
    /// Notes who is new here, and who was taken out.
    fn meet(&mut self, here: BTreeSet<Address>) -> Vec<LogRecord> {
        let before = std::mem::replace(&mut self.here, here);
        if !std::mem::replace(&mut self.is_known, true) {
            return Vec::new();
        }
        let came = self
            .here
            .difference(&before)
            .map(|agent| (agent, "is in the room"));
        let left = before.difference(&self.here);
        let left = left.map(|agent| (agent, "is not in the room any more"));
        let write = |(agent, what): (&Address, &str)| {
            let text = format!("{agent} {what}");
            record(LogLevel::Info, LogPart::Agents, text).about(&about(agent))
        };
        came.chain(left).map(write).collect()
    }
}

fn asking(active: &Active) -> BTreeSet<Address> {
    let open = active.engine.dialogs().into_iter();
    let who = open.filter_map(|item| match item.event {
        Event::Dialog(dialog) => Some(Address {
            agent: dialog.from,
            machine: item.machine,
        }),
        _ => None,
    });
    who.collect()
}

/// The one who waits longest first, and each only once.
fn names(waits: &[&Waiting]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for one in waits {
        let name = match (&one.from, one.is_own) {
            (Some(agent), _) => agent.to_string(),
            (None, true) => YOU.into(),
            (None, false) => "another Human".into(),
        };
        if !names.contains(&name) && names.len() < MAX_WAITS {
            names.push(name);
        }
    }
    names
}

fn about(agent: &Address) -> String {
    format!("agent:{agent}")
}

fn told(one: &NoAnswer, news: &News) -> Option<LogRecord> {
    let agent = &one.agent;
    let (level, text, why, fix) = match news {
        News::None => return None,
        News::Over => {
            let text = format!("{agent} answers again");
            (LogLevel::Info, text, String::new(), String::new())
        }
        News::Began => {
            let level = match one.cause.is_fault() {
                true => LogLevel::Warning,
                false => LogLevel::Info,
            };
            let again = match one.times {
                1 => String::new(),
                times => format!(" ({times} times)"),
            };
            let text = format!("{agent}: {}{again}", one.what);
            let why = format!("{} {}", one.means, one.waiting());
            (level, text, why.trim_end().to_owned(), one.next.clone())
        }
    };
    Some(LogRecord {
        why,
        fix,
        ..record(level, LogPart::Agents, text).about(&about(agent))
    })
}
