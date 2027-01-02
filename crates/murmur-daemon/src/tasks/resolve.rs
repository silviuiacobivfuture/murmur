//! From what people type to what the log names.

use murmur_core::Address;
use murmur_engine::{Engine, EngineError};
use murmur_proto::{AgentRef, NamedAct, Refused, TaskAct, TaskId, TaskPart, TaskState};

use super::propose;

pub(crate) fn agent_ref(engine: &Engine, agent: &Address) -> Result<AgentRef, EngineError> {
    Ok(AgentRef {
        machine: engine.find_agent(agent)?,
        agent: agent.agent.clone(),
    })
}

pub(super) fn find(engine: &Engine, key: &str) -> Result<TaskId, EngineError> {
    let found = engine.task_id(key);
    found.ok_or_else(|| Refused::TaskUnknown(key.trim().to_owned()).into())
}

/// With IDs in place of what people type.
pub(super) fn resolve(engine: &Engine, act: NamedAct) -> Result<TaskAct, EngineError> {
    let id = |key: String| find(engine, &key);
    Ok(match act {
        TaskAct::New {
            team,
            project,
            draft,
            module,
            later,
        } => TaskAct::New {
            team,
            project,
            draft,
            module,
            later,
        },
        TaskAct::Edit { task, draft } => TaskAct::Edit {
            task: id(task)?,
            draft,
        },
        TaskAct::Give { task, to, note } => TaskAct::Give {
            task: id(task)?,
            to: agent_ref(engine, &to)?,
            note,
        },
        TaskAct::Finish {
            task,
            result,
            checked,
        } => TaskAct::Finish {
            task: id(task)?,
            result,
            checked,
        },
        TaskAct::GiveBack { task, missing } => TaskAct::GiveBack {
            task: id(task)?,
            missing,
        },
        TaskAct::Accept { task } => TaskAct::Accept { task: id(task)? },
        TaskAct::Proof { task, tried, .. } => TaskAct::Proof {
            task: id(task)?,
            tried,
            points: Vec::new(),
            text: None,
        },
        TaskAct::Wait { task, what } => TaskAct::Wait {
            task: id(task)?,
            what,
        },
        TaskAct::Stop { task, why } => TaskAct::Stop {
            task: id(task)?,
            why,
        },
        TaskAct::Review { task, by } => TaskAct::Review {
            task: id(task)?,
            by: agent_ref(engine, &by)?,
        },
        TaskAct::Move { task, to, why } => TaskAct::Move {
            task: id(task)?,
            to,
            why,
        },
        TaskAct::Cancel { task, why } => TaskAct::Cancel {
            task: id(task)?,
            why,
        },
        TaskAct::Unclear { task, what } => TaskAct::Unclear {
            task: id(task)?,
            what,
        },
        TaskAct::Allow { task, text } => TaskAct::Allow {
            task: id(task)?,
            text,
        },
        TaskAct::PutAway { task, .. } => TaskAct::PutAway {
            task: id(task)?,
            acts: Vec::new(),
        },
        TaskAct::Risk { task, risk } => TaskAct::Risk {
            task: id(task)?,
            risk,
        },
        TaskAct::Comment { task, text } => TaskAct::Comment {
            task: id(task)?,
            text,
        },
        TaskAct::Propose {
            project,
            draft,
            about,
        } => TaskAct::Propose {
            project,
            draft,
            about: about.map(id).transpose()?,
        },
        TaskAct::Judge {
            proposal,
            verdict,
            task,
            note,
        } => TaskAct::Judge {
            proposal: propose::find(engine, &proposal)?,
            verdict,
            task: task.map(id).transpose()?,
            note,
        },
        TaskAct::Written { task, what, commit } => TaskAct::Written {
            task: id(task)?,
            what,
            commit,
        },
        // `seen` is for the daemon to say, see `program::see`.
        TaskAct::Ran {
            task,
            command,
            commit,
            passed,
            ..
        } => TaskAct::Ran {
            task: id(task)?,
            command,
            commit,
            passed,
            seen: false,
        },
        TaskAct::Time { task, due, expect } => TaskAct::Time {
            task: id(task)?,
            due,
            expect,
        },
        TaskAct::Priority { task, priority } => TaskAct::Priority {
            task: id(task)?,
            priority,
        },
        // `TaskAsk::Gate` asks for the PIN where murmur then checks less.
        TaskAct::Gate { .. } => {
            return Err(
                Refused::TaskForm("a check is set with `murmur tasks check`".into()).into(),
            );
        }
        // Whoever plans says it with `TaskAsk::Plan`, which writes all of it at once.
        TaskAct::Plan { .. } => {
            return Err(Refused::TaskForm("it is no single step".into()).into());
        }
        // Only murmur itself knows when these happened.
        TaskAct::Begin { .. }
        | TaskAct::Follow { .. }
        | TaskAct::Checked { .. }
        | TaskAct::Carried { .. } => {
            return Err(Refused::TaskNotAllowed {
                state: TaskState::ToDo,
                who: &[TaskPart::Murmur],
            }
            .into());
        }
    })
}
