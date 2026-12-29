//! Requests about tasks. What is done to them is in `tasks`.

use murmur_proto::{Failure, Refused, Reply, TaskAsk, TaskList};

use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Active, Hub},
    tasks,
};

pub(super) async fn handle(
    _house: &House,
    hub: &Hub,
    ask: TaskAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TaskAsk::List { team, closed } => hub.with(|active| {
            let mut all: Vec<_> = tasks::all(hub, active)
                .into_iter()
                .map(|task| task.info)
                .collect();
            all.retain(|info| {
                (closed || info.state.is_open()) && team.as_ref().is_none_or(|of| *of == info.team)
            });
            Ok::<_, DaemonError>(Reply::Tasks(TaskList {
                more: all.len() > murmur_proto::MAX_TASKS,
                tasks: all.into_iter().take(murmur_proto::MAX_TASKS).collect(),
                problem: problem(active),
            }))
        }),
        TaskAsk::Show { task } => hub.with(|active| {
            if !active.engine.has_tasks() {
                return Err(DaemonError::from(Refused::TasksOff));
            }
            let id = active.engine.task_id(&task);
            let all = tasks::all(hub, active).into_iter();
            let mut found = all.filter(|task| id.is_some() && task.id == id);
            let found = found.next();
            let found = found.ok_or_else(|| Refused::TaskUnknown(task.trim().to_owned()))?;
            Ok(Reply::Task(found))
        }),
        TaskAsk::Act { from, act, sure } => tasks::act(hub, from, act, sure, by),
        TaskAsk::Refresh => Err(Refused::PlaneNotConnected.into()),
    }
}

/// Why there are none, or why they may be old.
fn problem(active: &Active) -> Option<Failure> {
    let engine = &active.engine;
    if !engine.has_tasks() {
        return Some(Failure::from(&Refused::TasksOff));
    }
    match engine.plane() {
        None => Some(Failure::from(&Refused::PlaneNotConnected)),
        Some(plane) => plane.problem.clone(),
    }
}
