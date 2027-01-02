//! What the asker needs from the engine: which projects there are, what was done to
//! tasks, and who works on them. All of it goes through here.

use std::collections::BTreeMap;

use murmur_engine::Engine;
use murmur_plane::Id;
use murmur_proto::{
    AgentRef, Author, EntryId, ProjectInfo, SharedTasks, Task, TaskAct, TaskEntry, TaskId,
};

use super::authors::Before;
use crate::{DaemonError, hub::now};

/// A project that agents of the room work in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Given {
    pub(super) id: Id,
    pub(super) key: String,
    pub(super) name: String,
    /// The state that stands for Review, by its ID or name. `None` if a label does.
    pub(super) review: Option<String>,
}

/// Whether the room is connected to this Plane.
pub(super) fn is_allowed(engine: &Engine, address: &str, workspace: &str) -> bool {
    engine.allowed_plane() == Some((address, workspace))
}

/// The projects of the room, if it works with tasks. Nothing else is ever asked for.
pub(super) fn given(engine: &Engine) -> Vec<Given> {
    #[cfg(test)]
    if let Some(given) = super::tests::log::given(engine) {
        return given;
    }
    let settings = engine.room_settings();
    let projects = settings.projects.into_iter().filter(|_| settings.tasks);
    // Whatever is no ID cannot be asked for.
    let given = |project: ProjectInfo| {
        Some(Given {
            id: project.id.0.parse().ok()?,
            key: project.key,
            name: project.name,
            review: project.review,
        })
    };
    projects.filter_map(given).collect()
}

/// What the asker still has to carry out, in order.
pub(super) fn unsent(engine: &Engine) -> Vec<(EntryId, TaskEntry)> {
    #[cfg(test)]
    if let Some(acts) = super::tests::log::unsent(engine) {
        return acts;
    }
    engine.unsent()
}

/// The texts that the tasks of these acts have here, as `text_mark` tells them: by the
/// log, and in the last list. Murmur's own new text is in the list only later.
pub(super) fn texts(
    engine: &Engine,
    acts: &[(EntryId, TaskEntry)],
    list: &[Task],
) -> BTreeMap<TaskId, Vec<String>> {
    let mut texts: BTreeMap<TaskId, Vec<String>> = BTreeMap::new();
    if acts.is_empty() {
        return texts;
    }
    let all = engine.tasks();
    for task in all.iter().chain(list) {
        let Some(id) = &task.id else { continue };
        if acts.iter().any(|(_, entry)| entry.act.task() == Some(id)) {
            texts
                .entry(id.clone())
                .or_default()
                .push(task.info.seen.clone());
        }
    }
    texts
}

/// The tasks in the last list with a text that the Human allowed.
pub(super) fn before(engine: &Engine, list: Option<&SharedTasks>) -> BTreeMap<TaskId, Before> {
    let allowed = engine.allowed_as_written();
    let tasks = list.into_iter().flat_map(|list| &list.tasks);
    let before = tasks.filter_map(|task| {
        let id = task.id.clone().filter(|id| allowed.contains(id))?;
        let before = Before {
            title: task.info.title.clone(),
            seen: task.info.seen.clone(),
            since: task.info.since,
        };
        Some((id, before))
    });
    before.collect()
}

/// Who works on each task, by the log.
pub(super) fn workers(engine: &Engine) -> Option<BTreeMap<TaskId, AgentRef>> {
    #[cfg(test)]
    if let Some(workers) = super::tests::log::workers(engine) {
        return workers;
    }
    let machines: BTreeMap<_, _> = engine
        .machines()
        .into_iter()
        .map(|(id, name)| (name.to_string(), id))
        .collect();
    let worker = |task: Task| {
        let worker = task.info.worker?;
        let machine = *machines.get(worker.machine.as_str())?;
        let agent = worker.agent;
        Some((task.id?, AgentRef { machine, agent }))
    };
    Some(engine.tasks().into_iter().filter_map(worker).collect())
}

/// Notes what became of an act, by murmur itself. Returns the entry that says so.
pub(super) fn carried(
    engine: &mut Engine,
    entry: EntryId,
    task: Option<TaskId>,
    refused: Option<String>,
) -> Result<Option<EntryId>, DaemonError> {
    #[cfg(test)]
    if super::tests::log::carried(engine, entry, task.as_ref(), refused.as_deref()) {
        return Ok(None);
    }
    let act = TaskAct::Carried {
        entry,
        task,
        refused,
        key: None,
    };
    let told = engine.act_alone(Author::Somebody, act, Vec::new(), now())?;
    Ok(Some(told))
}
