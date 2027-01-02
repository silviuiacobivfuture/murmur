//! `murmur tasks check`: one check of one task or goal, on, off or passed once. The Human
//! decides it, so an agent that runs this command is refused.

use murmur_proto::{Check, GateSet, Reply, Request, TaskAsk, TaskPlace};

use crate::{
    CliError, Env,
    commands::{Outcome, changes::by_hand, finish},
    daemon::Daemon,
    look::Look,
    text::{clean, indent},
};

fn said(check: Check, set: Option<GateSet>) -> String {
    let check = check.word();
    match set {
        Some(GateSet::On) => format!("The check \"{check}\" is on"),
        Some(GateSet::Off) => format!("The check \"{check}\" is off"),
        Some(GateSet::Once) => format!("The check \"{check}\" is passed once"),
        None => format!("The check \"{check}\" is as in the project"),
    }
}

pub async fn task(
    env: &mut Env,
    daemon: &mut Daemon,
    task: String,
    (check, set): (Check, Option<GateSet>),
) -> Result<String, CliError> {
    let ask = TaskAsk::Gate {
        task: Some(task),
        project: None,
        check,
        set,
    };
    let reply = daemon.request(env, &Request::Task(ask)).await?;
    let Reply::Task(shown) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    let (key, words) = (clean(&shown.info.key), said(check, set));
    Ok(match shown.info.place.goal {
        true => format!("{words} for {key} and its tasks."),
        false => format!("{words} for {key}."),
    })
}

/// Each open task of a project passes a check once.
pub async fn project(env: &mut Env, daemon: &mut Daemon, key: &str, check: Check) -> Outcome {
    by_hand(env)?;
    let set = Some(GateSet::Once);
    let ask = TaskAsk::Gate {
        task: None,
        project: Some(key.to_owned()),
        check,
        set,
    };
    let reply = daemon.request(env, &Request::Task(ask)).await?;
    let words = said(check, set);
    let text = format!("{words} by each open task of {}.", clean(key));
    finish(env, &reply, &text)
}

/// For `murmur tasks show`.
pub fn lines(look: &Look, place: &TaskPlace) -> String {
    let all = place.gates.iter();
    let all = all.map(|gate| format!("{} for this task", said(gate.check, Some(gate.set))));
    all.map(|line| indent(&line, 2, look.width)).collect()
}
