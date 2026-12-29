//! Stands in for what the engine knows of teams and tasks. All machines of a room
//! see it at once, as if the log had just arrived everywhere.

use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use murmur_core::MachineId;
use murmur_engine::Engine;
use murmur_proto::{AgentRef, EntryId, TaskEntry, TaskId};

use super::super::port::Given;
use crate::hub::lock;

#[derive(Default)]
pub(in crate::plane) struct Log {
    pub(in crate::plane) given: Vec<Given>,
    pub(in crate::plane) acts: Vec<(EntryId, TaskEntry)>,
    pub(in crate::plane) workers: Option<BTreeMap<TaskId, AgentRef>>,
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

pub(in crate::plane) fn given(engine: &Engine) -> Option<Vec<Given>> {
    of(engine, |log| log.given.clone())
}

pub(in crate::plane) fn unsent(engine: &Engine) -> Option<Vec<(EntryId, TaskEntry)>> {
    of(engine, |log| log.acts.clone())
}

pub(in crate::plane) fn workers(engine: &Engine) -> Option<BTreeMap<TaskId, AgentRef>> {
    of(engine, |log| log.workers.clone()).flatten()
}

pub(in crate::plane) fn carried(
    engine: &Engine,
    entry: EntryId,
    task: Option<TaskId>,
    refused: Option<String>,
) {
    of(engine, |log| {
        log.acts.retain(|(id, _)| *id != entry);
        log.carried.push((entry, task, refused));
    });
}
