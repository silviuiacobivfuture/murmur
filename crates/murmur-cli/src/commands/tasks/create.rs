//! A new task, and who gets it.

use std::cell::RefCell;

use murmur_core::Address;
use murmur_proto::{Planned, Sender, Status, TaskAct, TaskAsk, TaskPlan};

use super::{
    act::{send, send_as},
    place, write,
};
use crate::{CliError, Env, args::Tasks, daemon::Daemon};

pub async fn create(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    command: Tasks,
) -> Result<String, CliError> {
    let Tasks::New {
        title,
        draft,
        project,
        later,
        goal,
        to,
        plan,
    } = command
    else {
        return Err(CliError::UnexpectedReply);
    };
    // A wrong name stops it before anything is created.
    let to = to.map(|to| to.parse::<Address>()).transpose()?;
    let plan = place::plan(status, plan, goal);
    let act = write::new(env, status, title, draft, project, later)?;
    let next = match (goal, later, &to) {
        (true, ..) => " The lead makes tasks for it.",
        (_, true, _) => " Nobody begins it before you move it to To do.",
        (.., Some(_)) => "",
        (.., None) if status.lead.is_none() => {
            " This room has no lead yet. murmur chooses one, or you give it to an agent with `murmur tasks give`."
        }
        (.., None) => " The lead gives it to an agent.",
    };
    let made = RefCell::new(String::new());
    let done = |key: &str| {
        key.clone_into(&mut made.borrow_mut());
        format!("Created {key}.{next}")
    };
    let said = if plan == TaskPlan::default() {
        send(env, daemon, act, done).await?
    } else {
        let ask = |sure| TaskAsk::Plan {
            from: Sender::User,
            task: Planned::New(act.clone()),
            plan: plan.clone(),
            sure,
        };
        send_as(env, daemon, ask, done).await?
    };
    let Some(to) = to else {
        return Ok(said);
    };
    // The task stays, also if the agent does not get it.
    env.note(&said);
    let done = format!("Gave it to {to}.");
    let act = TaskAct::Give {
        task: made.into_inner(),
        to,
        note: String::new(),
    };
    send(env, daemon, act, |_| done.clone()).await
}
