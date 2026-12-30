//! Requests about tasks. What is done to them is in `tasks`.

use murmur_proto::{Failure, PlaneInfo, Refused, Reply, TaskAsk, TaskList};

use crate::{
    DaemonError,
    clients::By,
    house::House,
    hub::{Active, Hub},
    plane, tasks,
};

pub(super) async fn handle(
    _house: &House,
    hub: &Hub,
    ask: TaskAsk,
    by: &By,
) -> Result<Reply, DaemonError> {
    match ask {
        TaskAsk::List { project, closed } => {
            let plane = plane::info(hub);
            hub.with(|active| {
                let mut all: Vec<_> = tasks::all(hub, active)
                    .into_iter()
                    .map(|task| task.info)
                    .collect();
                all.retain(|info| {
                    (closed || tasks::is_listed(info))
                        && project
                            .as_ref()
                            .is_none_or(|of| of.eq_ignore_ascii_case(&info.project))
                });
                Ok::<_, DaemonError>(Reply::Tasks(TaskList {
                    more: all.len() > murmur_proto::MAX_TASKS,
                    tasks: all.into_iter().take(murmur_proto::MAX_TASKS).collect(),
                    problem: problem(active, plane),
                }))
            })
        }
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
        TaskAsk::Refresh => plane::refresh(hub).await.map(|()| Reply::Done),
    }
}

/// Why there are none, or why they may be old.
fn problem(active: &Active, plane: Option<PlaneInfo>) -> Option<Failure> {
    let engine = &active.engine;
    if !engine.has_tasks() {
        return Some(Failure::from(&Refused::TasksOff));
    }
    match plane.or_else(|| engine.plane().cloned()) {
        None => Some(Failure::from(&Refused::PlaneNotConnected)),
        Some(plane) => plane.problem,
    }
}
