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
                let mut proposals = tasks::proposals(active, closed);
                proposals.retain(|one| project.is_none() || one.project == project);
                Ok::<_, DaemonError>(Reply::Tasks(TaskList {
                    proposals,
                    more: all.len() > murmur_proto::MAX_TASKS,
                    tasks: all.into_iter().take(murmur_proto::MAX_TASKS).collect(),
                    problem: problem(active, plane),
                }))
            })
        }
        TaskAsk::Show { task } => hub.with(|active| {
            if let Some(missing) = active.engine.no_tasks_because(true) {
                return Err(DaemonError::from(missing));
            }
            let id = active.engine.task_id(&task);
            let all = tasks::all(hub, active).into_iter();
            let mut found = all.filter(|task| id.is_some() && task.id == id);
            let mut found = found.next();
            if let (Some(found), Some(id)) = (&mut found, &id) {
                found.answers = active.engine.task_answers(id);
            }
            let found = found.ok_or_else(|| Refused::TaskUnknown(task.trim().to_owned()))?;
            Ok(Reply::Task(found))
        }),
        TaskAsk::Act { from, act, sure } => tasks::act(hub, from, act, sure, by),
        TaskAsk::Plan {
            from,
            task,
            plan,
            sure,
        } => tasks::plan(hub, &from, task, plan, sure, by),
        TaskAsk::Levels {
            project,
            set,
            program,
        } => {
            let levels = tasks::levels(hub, project.as_deref(), (set, program), by)?;
            Ok(Reply::Levels(levels))
        }
        TaskAsk::Pace { project, set } => {
            let paces = tasks::paces(hub, project.as_deref(), set, by)?;
            Ok(Reply::Paces(paces))
        }
        TaskAsk::Gate {
            task,
            project,
            check,
            set,
        } => {
            let of = (task.as_deref(), project.as_deref());
            tasks::gate(hub, of, (check, set), by)
        }
        TaskAsk::Refresh => plane::refresh(hub).await.map(|()| Reply::Done),
        TaskAsk::Flow { project } => {
            let plane = plane::info(hub);
            let mut flows = tasks::flows(hub, project.as_deref())?;
            hub.with(|active| {
                let known = plane.as_ref().or_else(|| active.engine.plane());
                flows.at = known.and_then(|plane| plane.at);
                flows.problem = problem(active, plane);
                Ok::<_, DaemonError>(Reply::Flows(flows))
            })
        }
    }
}

/// Why there are none, or why they may be old.
fn problem(active: &Active, plane: Option<PlaneInfo>) -> Option<Failure> {
    let engine = &active.engine;
    match engine.no_tasks_because(plane.is_some()) {
        Some(missing) => Some(Failure::from(&missing)),
        None => plane.or_else(|| engine.plane().cloned())?.problem,
    }
}
