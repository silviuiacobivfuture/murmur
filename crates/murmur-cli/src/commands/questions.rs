//! `murmur questions`: what agents ask the Human.

use murmur_core::{Address, Recipient};
use murmur_proto::{Event, Item, Reply, Request, Sender, Status};

use super::{
    Outcome, finish,
    messages::{self, Names},
    when_back,
};
use crate::{
    CliError, Env,
    args::Questions,
    daemon::Daemon,
    error::exit,
    ids::{pick, short},
    look::{Look, Tone},
    table::{cell, column, table},
};

const LIST: &str = "murmur questions";

pub async fn run(env: &mut Env, command: Option<Questions>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let Some(Questions::Answer { id, text }) = command else {
        return list(env, &status);
    };
    // An agent must not answer in the Human's name.
    if env.inside_claude {
        return Err(CliError::UnnamedAgent);
    }
    let item = pick(&id, &status.questions, LIST)?;
    let Event::Question(question) = &item.event else {
        return Err(CliError::UnexpectedReply);
    };
    let to = Address {
        agent: question.from.clone(),
        machine: item.machine.clone(),
    };
    let text = match text {
        // A number chooses one of the answers offered.
        Some(text) => match text.trim().parse::<usize>() {
            Ok(n) if n >= 1 => question.options.get(n - 1).cloned().unwrap_or(text),
            _ => text,
        },
        None => env.read_text()?,
    };
    if text.trim().is_empty() {
        return Err(CliError::NothingToSend);
    }
    let done = format!("Answered {to}.{}", when_back(&status, &to.machine));
    let request = answer(item, to, text);
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, &done)
}

/// The Human's answer to a question of this agent.
pub fn answer(question: &Item, to: Address, text: String) -> Request {
    Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to),
        text,
        files: vec![],
        reply_to: Some(question.id),
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

fn list(env: &mut Env, status: &Status) -> Outcome {
    let open = &status.questions;
    if env.json {
        env.print_json(&Reply::Items {
            items: open.clone(),
        })?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if open.is_empty() {
        "No agent is waiting for an answer from you.".into()
    } else {
        let names = Names::new(status, open);
        let blocks: Vec<_> = open
            .iter()
            .map(|item| messages::block(&look, &names, item, true))
            .collect();
        let hint = "Answer with `murmur questions answer <id> <text or number>`.";
        blocks.join("\n") + "\n" + &look.hint(hint)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

/// A compact list for other views.
pub fn view(look: &Look, open: &[Item]) -> String {
    let rows: Vec<_> = open
        .iter()
        .filter_map(|item| {
            let Event::Question(question) = &item.event else {
                return None;
            };
            Some(vec![
                cell(Tone::Strong, short(item.id)),
                format!("{}@{}", question.from, item.machine).into(),
                messages::preview(&item.event).into(),
            ])
        })
        .collect();
    let columns = [
        column("ID"),
        column("FROM"),
        column("QUESTION").flexible().optional(1),
    ];
    table(look, &columns, &rows) + &look.hint("Read and answer them with `murmur questions`.")
}
