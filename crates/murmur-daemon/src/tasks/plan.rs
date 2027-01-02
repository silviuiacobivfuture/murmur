//! What tasks have to do with each other, from whoever plans them: goals, their order,
//! what can go wrong, and what the Human has to answer first.

use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{Planned, Reply, Sender, TaskAct, TaskId, TaskPlan};

use super::{
    give::{Asked, check_asked, shown},
    propose,
    resolve::{find, resolve},
    turns,
};
use crate::{
    DaemonError,
    clients::By,
    hub::{Hub, now},
};

/// With IDs in place of what people type.
fn known(engine: &Engine, plan: TaskPlan) -> Result<TaskPlan<TaskId>, EngineError> {
    let id = |key: String| find(engine, &key);
    let after = plan.after.map(|all| all.into_iter().map(id).collect());
    Ok(TaskPlan {
        goal: plan.goal,
        part_of: plan.part_of.map(id).transpose()?,
        after: after.transpose()?,
        risk: plan.risk,
        questions: plan.questions,
        due: plan.due,
        expect: plan.expect,
        priority: plan.priority,
    })
}

/// Answers `TaskAsk::Plan`.
pub(crate) fn plan(
    hub: &Hub,
    from: &Sender,
    task: Planned<Address, String>,
    plan: TaskPlan,
    sure: bool,
    by: &By,
) -> Result<Reply, DaemonError> {
    let asked = Asked::new(hub, from, by);
    let done = hub.update(|engine| {
        check_asked(engine, from, &asked)?;
        let task = match task {
            Planned::New(act) => {
                let act = resolve(engine, act)?;
                match propose::instead(engine, &asked.author, act, Some(&plan)) {
                    act @ TaskAct::New { .. } => Planned::New(act),
                    act @ TaskAct::Propose { .. } => {
                        engine.act(asked.author.clone(), act, None, sure, now())?;
                        turns::acted_by(engine, &asked.author)?;
                        return Ok::<_, DaemonError>(None);
                    }
                    _ => return Err(EngineError::Internal.into()),
                }
            }
            Planned::Known(key) => Planned::Known(find(engine, &key)?),
        };
        let plan = known(engine, plan)?;
        let id = engine.plan_task(&asked.author, task, plan, sure, now())?;
        turns::acted_by(engine, &asked.author)?;
        Ok(Some(id))
    })?;
    shown(hub, done)
}
