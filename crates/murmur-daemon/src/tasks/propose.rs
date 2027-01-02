//! What agents propose that do not lead, and how the lead or the Human answers.

use murmur_engine::{Engine, EngineError, Judging};
use murmur_proto::{AgentRef, Author, EntryId, Judged, Proposal, TaskAct, TaskId, TaskPlan};

use super::{is_free, tell::said};
use crate::hub::now;

/// A new task or a new text by an agent that does not lead becomes a proposal. Where agents
/// are free of the checks, everybody writes tasks.
pub(super) fn instead(
    engine: &Engine,
    by: &Author,
    act: TaskAct<AgentRef, TaskId>,
    plan: Option<&TaskPlan>,
) -> TaskAct<AgentRef, TaskId> {
    if engine.may_lead(by) {
        return act;
    }
    match act {
        TaskAct::New {
            project, mut draft, ..
        } if !engine.is_free_project(project.as_ref()) => {
            if let Some(goal) = plan.and_then(|plan| plan.part_of.as_ref()) {
                draft.why = format!("{}\n\nIt can be a part of {goal}.", draft.why.trim());
            }
            TaskAct::Propose {
                project,
                draft,
                about: None,
            }
        }
        TaskAct::Edit { task, draft } if !is_free_task(engine, &task) => TaskAct::Propose {
            project: None,
            draft,
            about: Some(task),
        },
        act => act,
    }
}

fn is_free_task(engine: &Engine, task: &TaskId) -> bool {
    let settings = engine.room_settings();
    let mut all = engine.tasks().into_iter();
    let found = all.find(|one| one.id.as_ref() == Some(task));
    found.is_some_and(|one| is_free(&settings, &one.info))
}

/// The lead and the Human answer. Returns the task that it became, if any.
pub(super) fn judge(
    engine: &mut Engine,
    by: &Author,
    act: TaskAct<AgentRef, TaskId>,
    sure: bool,
) -> Result<Option<TaskId>, EngineError> {
    let TaskAct::Judge {
        proposal: TaskId::New(proposal),
        verdict,
        task,
        note,
    } = act
    else {
        return Err(EngineError::Internal);
    };
    let how = Judging {
        proposal,
        verdict,
        task,
        note,
    };
    engine.judge(by, how, sure, now())?;
    let all = engine.proposals(true).into_iter();
    let mut answers = all.filter(|(id, _)| *id == proposal);
    let task = answers
        .next()
        .and_then(|(_, one)| one.answer)
        .and_then(|answer| answer.task);
    Ok(task.and_then(|key| engine.task_id(&key)))
}

/// What is typed for a proposal, as the log names it.
pub(super) fn find(engine: &Engine, typed: &str) -> Result<TaskId, EngineError> {
    engine.proposal_id(typed).map(TaskId::New)
}

fn by_whom(one: &Proposal) -> String {
    let by = one.by.as_ref().map(ToString::to_string);
    by.unwrap_or_else(|| "An agent that left".into())
}

/// What the lead does not know yet, and what it knows then. The next lead knows nothing, so
/// it hears of all that wait.
pub(super) fn for_lead(engine: &Engine, known: &[EntryId]) -> (Vec<String>, Vec<EntryId>) {
    let open = engine.proposals(false);
    let fresh = open.iter().filter(|(id, _)| !known.contains(id));
    let lines = fresh.map(|(_, one)| {
        let what = match &one.about {
            Some(task) => format!("another text for {task}"),
            None => "a task".into(),
        };
        format!(
            "{} proposes {what}: {}. Its key is {}. Read it with `tasks`, and answer with \
             `task_answer`",
            by_whom(one),
            said(&one.title),
            one.key
        )
    });
    (lines.collect(), open.iter().map(|(id, _)| *id).collect())
}

/// Answers to what an agent proposed.
pub(super) fn answers(
    engine: &Engine,
    known: &[EntryId],
    me: &murmur_core::Address,
) -> (Vec<String>, Vec<EntryId>) {
    let all = engine.proposals_answered(me);
    let fresh = all.iter().filter(|(id, _)| !known.contains(id));
    let lines = fresh.filter_map(|(_, one)| {
        let answer = one.answer.as_ref()?;
        let note = match answer.note.trim() {
            "" => String::new(),
            note => format!(": {}", said(note)),
        };
        let word = match answer.verdict {
            Judged::Refused => "do not do it",
            _ => "do not begin it before you have it",
        };
        Some(format!(
            "Your proposal {} {}{note}. So {word}",
            said(&one.title),
            answer.words()
        ))
    });
    (lines.collect(), all.iter().map(|(id, _)| *id).collect())
}
