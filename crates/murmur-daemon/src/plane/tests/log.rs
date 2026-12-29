//! Stands in for what the engine knows of teams and tasks. All machines of a room
//! see it at once, as if the log had just arrived everywhere.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{AgentRef, EntryId, TaskEntry, TaskId, TeamInfo};

use super::super::port::Given;
use crate::hub::lock;

pub(in crate::plane) type Todo = Box<dyn FnOnce(&mut Engine) + Send>;

#[derive(Default)]
pub(in crate::plane) struct Log {
    pub(in crate::plane) given: Vec<Given>,
    pub(in crate::plane) acts: Vec<(EntryId, TaskEntry)>,
    pub(in crate::plane) workers: Option<BTreeMap<TaskId, AgentRef>>,
    /// The engines have their own log, and only the settings of teams are made up.
    pub(in crate::plane) is_real: bool,
    pub(in crate::plane) teams: Vec<TeamInfo>,
    pub(in crate::plane) todo: Vec<(MachineId, Todo)>,
    /// What was reported, in order.
    pub(in crate::plane) carried: Vec<(EntryId, Option<TaskId>, Option<String>)>,
}

/// By the keys of machines, which are different in every room.
static LOGS: Mutex<BTreeMap<MachineId, Arc<Mutex<Log>>>> = Mutex::new(BTreeMap::new());

/// Gives these machines one log.
pub(in crate::plane) fn share(machines: &[MachineId]) -> Arc<Mutex<Log>> {
    let log = Arc::new(Mutex::new(Log::default()));
    let all = machines.iter().map(|id| (*id, log.clone()));
    lock(&LOGS).extend(all);
    log
}

fn of<T>(engine: &Engine, read: impl FnOnce(&mut Log) -> T) -> Option<T> {
    let log = lock(&LOGS).get(&engine.id()).cloned()?;
    let mut log = lock(&log);
    Some(read(&mut log))
}

/// `None` once the log of the engine itself counts.
fn made_up<T>(engine: &Engine, read: impl FnOnce(&mut Log) -> T) -> Option<T> {
    of(engine, |log| (!log.is_real).then(|| read(log))).flatten()
}

/// Whatever this machine is to do next, with its own engine. Whether it did
/// something, which others have to hear of.
pub(in crate::plane) fn prepare(engine: &mut Engine) -> bool {
    let own = engine.id();
    let found = of(engine, |log| {
        let mine = log.todo.iter().position(|(id, _)| *id == own);
        (
            log.teams.clone(),
            mine.map(|index| log.todo.remove(index).1),
        )
    });
    let Some((teams, todo)) = found else {
        return false;
    };
    if !teams.is_empty() {
        engine.pretend_teams(teams);
    }
    todo.map(|todo| todo(engine)).is_some()
}

pub(in crate::plane) fn given(engine: &Engine) -> Option<Vec<Given>> {
    of(engine, |log| log.given.clone())
}

pub(in crate::plane) fn unsent(engine: &Engine) -> Option<Vec<(EntryId, TaskEntry)>> {
    made_up(engine, |log| log.acts.clone())
}

pub(in crate::plane) fn workers(engine: &Engine) -> Option<Option<BTreeMap<TaskId, AgentRef>>> {
    made_up(engine, |log| log.workers.clone())
}

/// Whether it was noted here, and not in the engine.
pub(in crate::plane) fn carried(
    engine: &Engine,
    entry: EntryId,
    task: Option<&TaskId>,
    refused: Option<&str>,
) -> bool {
    of(engine, |log| {
        log.acts.retain(|(id, _)| *id != entry);
        let noted = (entry, task.cloned(), refused.map(str::to_owned));
        log.carried.push(noted);
        !log.is_real
    })
    .unwrap_or(false)
}
