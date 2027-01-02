//! Each machine of the Human keeps the critical records of the others. So when one dies, the
//! others already have what helps to find out why.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use murmur_core::MachineId;
use murmur_log::{Limits, Log, Wanted};
use murmur_proto::{LogRecord, LogWanted, PeerAnswer, PeerAsked, PeerOwn, PeerOwnAnswer};
use tokio::{
    sync::Notify,
    task::block_in_place,
    time::{sleep, timeout},
};

use super::{MAX_LOG, fits};
use crate::{
    DaemonError,
    house::{House, hex},
    hub::{Hub, lock, now},
    human, vitals,
};

/// Beside the files of this machine's own log.
const FOLDER: &str = "others";
/// 5 MB for each machine.
const LIMITS: Limits = Limits {
    file_bytes: 1024 * 1024,
    files: 4,
    age: 14 * 24 * 60 * 60 * 1000,
};
/// Several faults often come together, and then go together.
const CALM: Duration = Duration::from_millis(300);
/// How long the others may take to hear that this machine stops.
const LAST: Duration = Duration::from_secs(3);
const AGAIN: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(crate) struct Copies {
    folder: PathBuf,
    open: Mutex<HashMap<MachineId, Log>>,
    /// The number of the last record that each other machine has. One that is not here was
    /// not asked yet on its connection.
    told: Mutex<HashMap<MachineId, u64>>,
    pub(super) news: Notify,
}

impl Copies {
    pub(super) fn new(folder: &Path) -> Self {
        Self {
            folder: folder.join(super::FOLDER).join(FOLDER),
            ..Self::default()
        }
    }

    fn of(&self, machine: MachineId) -> Result<Log, DaemonError> {
        let mut open = lock(&self.open);
        if let Some(log) = open.get(&machine) {
            return Ok(log.clone());
        }
        let log = Log::open_copy(&self.folder.join(hex(&machine.0)), LIMITS)?;
        open.insert(machine, log.clone());
        Ok(log)
    }

    /// What this machine kept of one that does not answer.
    pub(super) fn read(
        &self,
        machine: MachineId,
        wanted: &LogWanted,
    ) -> Result<Vec<LogRecord>, DaemonError> {
        let wanted = super::wanted(wanted.clone());
        block_in_place(|| Ok(self.of(machine)?.read(&wanted)?))
    }

    /// Deletes those of machines that said nothing for so long.
    fn tidy(&self) -> std::io::Result<()> {
        if !self.folder.try_exists()? {
            return Ok(());
        }
        for entry in std::fs::read_dir(&self.folder)? {
            let folder = entry?.path();
            let modified = std::fs::metadata(folder.join("log.jsonl")).and_then(|it| it.modified());
            let age = modified.ok().and_then(|at| at.elapsed().ok());
            if age.is_some_and(|age| age.as_millis() > u128::from(LIMITS.age)) {
                std::fs::remove_dir_all(folder)?;
            }
        }
        Ok(())
    }
}

/// Another machine of the Human wants this one to keep them.
pub(crate) fn keep(
    hub: &Hub,
    machine: MachineId,
    records: Vec<LogRecord>,
) -> Result<u64, DaemonError> {
    let log = hub.fleet.journal.copies.of(machine)?;
    for record in records {
        // Without a number it would get one of this machine.
        if record.number != 0 {
            vitals::said(hub, machine, &record);
            log.write(record);
        }
    }
    let newest = Wanted {
        limit: 1,
        ..Wanted::default()
    };
    let last = block_in_place(|| log.read(&newest))?.pop();
    Ok(last.map_or(0, |last| last.number))
}

pub(super) async fn run(house: Arc<House>) {
    let hub = house.first().hub.clone();
    let copies = hub.fleet.journal.copies.clone();
    if let Err(error) = block_in_place(|| copies.tidy()) {
        hub.problem(&error.into());
    }
    let mut changes = hub.fleet.changes.subscribe();
    loop {
        changes.borrow_and_update();
        send(&house).await;
        tokio::select! {
            () = copies.news.notified() => {}
            changed = changes.changed() => if changed.is_err() { return },
        }
        sleep(CALM).await;
    }
}

/// Before the connections end.
pub(crate) async fn send_last(house: &House) {
    // A connection that is new can refuse the first try.
    let all = async {
        while !send(house).await {
            sleep(AGAIN).await;
        }
    };
    let _ = timeout(LAST, all).await;
}

/// Gives each connected machine what it does not have yet. One that fails gets it later.
/// Returns whether all have it.
async fn send(house: &House) -> bool {
    let Some(group) = house.own.group() else {
        return true;
    };
    let copies = &group.fleet.journal.copies;
    let machines: Vec<_> = lock(&group.links).keys().copied().collect();
    // Another daemon of it can have lost them, so it is asked on each connection.
    lock(&copies.told).retain(|machine, _| machines.contains(machine));
    let mut all = tokio::task::JoinSet::new();
    for machine in machines {
        let group = group.clone();
        all.spawn(async move { send_to(&group, machine).await });
    }
    all.join_all().await.iter().all(Option::is_some)
}

async fn send_to(group: &Hub, machine: MachineId) -> Option<()> {
    let journal = &group.fleet.journal;
    let told = lock(&journal.copies.told).get(&machine).copied();
    let mut has = match told {
        Some(has) => has,
        None => give(group, machine, Vec::new()).await?,
    };
    loop {
        let records = journal.critical(has).ok()?;
        if records.is_empty() {
            lock(&journal.copies.told).insert(machine, has);
            return Some(());
        }
        let now_has = give(group, machine, records).await?;
        // Its disk may be full. Trying for ever would not help.
        if now_has <= has {
            return None;
        }
        has = now_has;
    }
}

async fn give(group: &Hub, machine: MachineId, records: Vec<LogRecord>) -> Option<u64> {
    let asked = PeerAsked::Own(PeerOwn::Keep(records));
    match human::ask(group, machine, &asked, None).await {
        Ok(PeerAnswer::Own(PeerOwnAnswer::Kept(last))) => Some(last),
        _ => None,
    }
}

impl super::Journal {
    /// The oldest ones after that number, and no more than one question can carry.
    fn critical(&self, after: u64) -> Result<Vec<LogRecord>, DaemonError> {
        let Some(log) = &self.log else {
            return Ok(Vec::new());
        };
        let wanted = Wanted {
            critical: true,
            after,
            since: now().saturating_sub(LIMITS.age),
            limit: usize::MAX,
            ..Wanted::default()
        };
        let mut records = block_in_place(|| log.read(&wanted))?;
        records.truncate(fits(records.iter()).min(MAX_LOG));
        Ok(records)
    }
}
