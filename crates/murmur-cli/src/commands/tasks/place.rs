//! What a task has to do with others and with the Human: its goal, its order, what can go
//! wrong, and what was asked about it.

use murmur_proto::{Reply, Request, Sender, Status, Task, TaskAsk, TaskPlace, TaskPlan, TaskState};

use super::{act::sent, key};
use crate::{
    CliError, Env,
    args::PlanWords,
    daemon::Daemon,
    look::Look,
    text::{clean, clean_lines, count, indent},
};

/// Lines below the state of a task.
pub fn place(look: &Look, task: &Task) -> String {
    let place = &task.info.place;
    let mut lines = Vec::new();
    if let Some((done, all)) = place.parts {
        let all = count(all, "task", "tasks");
        lines.push(format!("A goal of {all}, {done} done"));
    }
    if let Some(goal) = &place.part_of {
        lines.push(format!("A part of {}", clean(goal)));
    }
    if !place.after.is_empty() {
        let first: Vec<_> = place.after.iter().map(|key| clean(key)).collect();
        lines.push(format!("Comes after {}", first.join(", ")));
    }
    if !place.priority.is_none() {
        lines.push(format!(
            "Priority: {}",
            place.priority.word().to_lowercase()
        ));
    }
    if let Some(risk) = place.careful {
        lines.push(format!("Risky work: {}", risk.words()));
    }
    if let Some(why) = &place.not_ready {
        lines.push(format!("Nobody can begin it yet: {}", clean(why)));
    }
    let lines = lines.iter().map(|line| indent(line, 2, look.width));
    lines.collect()
}

/// Whether the command of the project passed before the task was finished.
pub fn program(look: &Look, task: &Task) -> String {
    let Some(program) = &task.program else {
        return String::new();
    };
    let command = clean(&program.command);
    let text = match program.passed {
        Some(at) => format!(
            "`{command}` passed {} before it was finished",
            crate::look::duration(program.at.saturating_sub(at) / 1000)
        ),
        None => format!("murmur could not see whether `{command}` passed"),
    };
    indent(&text, 2, look.width)
}

/// What the Human was asked, with their answers.
pub fn answers(look: &Look, task: &Task) -> String {
    let mut text = String::new();
    if !task.answers.is_empty() {
        text += &format!("\n{}", look.heading("Asked you"));
    }
    for one in &task.answers {
        text += &indent(clean_lines(&one.ask).trim(), 2, look.width);
        let answer = match &one.answer {
            Some(answer) => clean_lines(answer),
            None => "No answer yet. `murmur requests` has the question.".into(),
        };
        text += &indent(answer.trim(), 4, look.width);
    }
    text
}

/// Why a task needs a yes that was not written by a stranger.
pub fn risk(place: &TaskPlace) -> String {
    match place.careful {
        Some(risk) => format!("This is risky work: {}.", risk.words()),
        None => "Each task of this project needs your yes.".into(),
    }
}

/// With the names that the daemon knows. `after` and `part_of` can be in small letters.
pub fn plan(status: &Status, words: PlanWords, goal: bool) -> TaskPlan {
    let named = |typed: String| key(status, &typed);
    TaskPlan {
        goal,
        part_of: words.part_of.map(named),
        after: match words.after.is_empty() {
            true => None,
            false => Some(words.after.into_iter().map(named).collect()),
        },
        risk: words.risk.map(Into::into),
        questions: Vec::new(),
        due: words.due,
        expect: words.expect,
        priority: words.priority.map(Into::into),
    }
}

pub async fn change(
    env: &mut Env,
    daemon: &mut Daemon,
    task: String,
    plan: TaskPlan,
) -> Result<String, CliError> {
    if plan == TaskPlan::default() {
        return Err(CliError::Usage {
            message: "there is nothing to change yet".into(),
            fix: "use --part-of, --after, --risk, --priority, --due or --expect".into(),
        });
    }
    let ask = Request::Task(TaskAsk::Plan {
        from: Sender::User,
        task: murmur_proto::Planned::Known(task),
        plan,
        sure: false,
    });
    match daemon.request(env, &ask).await? {
        Reply::Task(task) => Ok(sent(&task.info, |key| format!("Planned {key}."))),
        Reply::Done => Ok("Done.".into()),
        _ => Err(CliError::UnexpectedReply),
    }
}

/// Whether the Human is asked before somebody goes on with it.
pub fn asks_first(task: &murmur_proto::TaskInfo) -> bool {
    task.place.asks_first && matches!(task.state, TaskState::ToDo | TaskState::InWork)
}
