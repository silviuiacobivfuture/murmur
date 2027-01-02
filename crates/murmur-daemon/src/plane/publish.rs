//! The list for all machines, put together from what the desk read.

use murmur_proto::{
    EntryId, Failure, PlaneInfo, PlaneKey, PlaneLack, PlanePerson, SharedTasks, Task, TaskId,
};

use super::{desk::Desk, kept::Link, news, port, share, shelf};
use crate::{
    DaemonError,
    hub::{Hub, lock, now},
    log::events,
};

/// How the connection looks, from the key or the last list.
pub(super) fn described(key: &PlaneKey, list: Option<&PlaneInfo>) -> PlaneInfo {
    let unknown = || PlanePerson {
        id: murmur_proto::PlaneId(String::new()),
        name: String::new(),
    };
    let account = key.account.clone();
    PlaneInfo {
        address: key.address.clone(),
        workspace: key.workspace.clone(),
        account: account.unwrap_or_else(unknown),
        you: key.you.clone(),
        asker: None,
        keepers: Vec::new(),
        at: list.and_then(|list| list.at),
        unsent: 0,
        problem: list.and_then(|list| list.problem.clone()),
        connection: None,
    }
}

/// Gives the list to all machines. Without a desk only what is said about the
/// connection is new.
pub(super) fn publish(
    hub: &Hub,
    key: &PlaneKey,
    desk: Option<&mut Desk>,
    problem: Option<Failure>,
) -> Result<(), DaemonError> {
    if let Some(desk) = &desk {
        note_human(hub, desk)?;
    }
    let is_new = hub.with(|active| {
        let engine = &mut active.engine;
        let now = hub.fleet.accounts.now();
        // Disconnected, or something was changed while Plane was asked.
        let id = match now.kept.of(engine) {
            Link::Here(one, usable) if usable == *key => one.id,
            _ => return Ok(false),
        };
        let given = port::given(engine);
        let mut live = lock(&hub.plane.live);
        let old = live.list.clone();
        let old = old.as_ref().map(|list| &list.list);
        let lacks = lacks(desk.as_deref(), old, &given);
        let is_off = lacks.iter().filter(|one| !one.off.is_empty());
        for one in is_off {
            let known = old.iter().flat_map(|old| &old.lacks);
            if !known
                .clone()
                .any(|old| old.project == one.project && old.off == one.off)
            {
                events::plane_leaves_out(hub, one);
            }
        }
        let (tasks, seen, own, wishes) = contents(desk, old, &given);
        let own_name = engine.machines().into_iter();
        let mut own_name = own_name.filter(|(id, _)| *id == engine.id());
        let mut plane = described(key, None);
        plane.asker = own_name.next().map(|(_, name)| name.to_string());
        plane.keepers = now.holders.get(&id).cloned().unwrap_or_default();
        plane.at = live.at;
        plane.problem = problem;
        // Empty would mean that everything is in the list.
        let nothing = EntryId {
            author: engine.id(),
            sequence: 0,
        };
        let mut list = SharedTasks {
            plane,
            tasks,
            seen: if seen.is_empty() { vec![nothing] } else { seen },
            lacks,
        };
        news::add(&mut live.news, wishes);
        let Some(text) = news::fit(&mut list) else {
            return Ok(false);
        };
        share::adopt(engine, &mut live, list, text, &own)
    })?;
    if is_new {
        hub.changed();
    }
    Ok(())
}

/// What the Human changes in Plane needs no yes of theirs. It is written down before
/// anybody has the new list, or their agents would stop for a moment.
fn note_human(hub: &Hub, desk: &Desk) -> Result<(), DaemonError> {
    let changed = hub.with(|active| {
        let engine = &mut active.engine;
        let mut live = lock(&hub.plane.live);
        share::load(engine, &mut live);
        let known = live.list.as_ref();
        let is_new = |(id, text): &(TaskId, String)| {
            let mut tasks = known.iter().flat_map(|known| &known.list.tasks);
            tasks.any(|task| task.id.as_ref() == Some(id) && task.info.seen != *text)
        };
        let mut changed = desk.by_human();
        changed.retain(is_new);
        Ok::<_, DaemonError>(changed)
    })?;
    if changed.is_empty() {
        return Ok(());
    }
    hub.update(|engine| engine.rewritten_by_human(&changed, now()))
}

/// What the projects lack, for those that were not read now as it was known.
fn lacks(desk: Option<&Desk>, old: Option<&SharedTasks>, given: &[port::Given]) -> Vec<PlaneLack> {
    let lack = |one: &port::Given| {
        let shelf = desk.and_then(|desk| desk.shelves.get(&one.id));
        if let Some(shelf) = shelf.filter(|shelf| shelf.lists.is_some()) {
            return shelf.lack(one);
        }
        let id = shelf::plane_id(one.id);
        let mut known = old.iter().flat_map(|list| &list.lacks);
        known.find(|lack| lack.project == id).cloned()
    };
    given.iter().filter_map(lack).collect()
}

type Contents = (Vec<Task>, Vec<EntryId>, Vec<Task>, Vec<news::News>);

/// What the desk has, and for projects that it could not read what was known.
fn contents(desk: Option<&mut Desk>, old: Option<&SharedTasks>, given: &[port::Given]) -> Contents {
    let old_tasks = old.map(|list| list.tasks.as_slice()).unwrap_or_default();
    let old_seen = old.map(|list| list.seen.as_slice()).unwrap_or_default();
    let Some(desk) = desk else {
        return (
            old_tasks.to_vec(),
            old_seen.to_vec(),
            Vec::new(),
            Vec::new(),
        );
    };
    let mut tasks = desk.tasks();
    let mut seen = desk.seen();
    let is_unread = |one: &&port::Given| {
        let shelf = desk.shelves.get(&one.id);
        shelf.is_none_or(|shelf| shelf.full.is_none())
    };
    let unread: Vec<_> = given.iter().filter(is_unread).collect();
    for one in &unread {
        let id = shelf::plane_id(one.id).0;
        let of_it = old_tasks.iter().filter(|task| share::is_of(task, &id));
        tasks.extend(of_it.cloned());
    }
    if !unread.is_empty() {
        seen = share::least(&seen, old_seen);
    }
    let own = std::mem::take(&mut desk.own).into_values().collect();
    (tasks, seen, own, std::mem::take(&mut desk.wishes))
}
