//! `murmur approvals`.

use murmur_proto::{Event, Item, Reply, Request, Status};

use super::{
    Outcome,
    messages::{self, Names},
    success, when_back,
};
use crate::{
    CliError, Env,
    args::Approvals,
    daemon::Daemon,
    error::exit,
    ids::{pick, short},
    look::{Look, Tone},
    table::{cell, column, table},
};

pub async fn run(env: &mut Env, command: Option<Approvals>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    match command.unwrap_or(Approvals::List) {
        Approvals::List => list(env, &status),
        Approvals::Allow { ids, note } => {
            decide(env, &mut daemon, &status, &ids, (true, note)).await
        }
        Approvals::Deny { ids, note } => {
            decide(env, &mut daemon, &status, &ids, (false, note)).await
        }
    }
}

fn list(env: &mut Env, status: &Status) -> Outcome {
    let waiting = &status.approvals;
    if env.json {
        env.print_json(&Reply::Items {
            items: waiting.clone(),
        })?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if waiting.is_empty() {
        "Nothing needs your approval.".into()
    } else {
        let names = Names::new(status, waiting);
        // The whole text, since the answer depends on it.
        let blocks: Vec<_> = waiting
            .iter()
            .map(|item| messages::block(&look, &names, item, true))
            .collect();
        let hint = "Answer with `murmur approvals allow <id>` or `murmur approvals deny <id>`. \
                    Add --note \"...\" to tell the agent more.";
        blocks.join("\n") + "\n" + &look.hint(hint)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn decide(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    ids: &[String],
    (allow, note): (bool, Option<String>),
) -> Outcome {
    let note = note.unwrap_or_default();
    // Resolve all of them first, so a typing mistake changes nothing.
    let mut chosen: Vec<&Item> = Vec::new();
    for id in ids {
        let item = pick(id, &status.approvals, "murmur approvals")?;
        if !chosen.iter().any(|other| other.id == item.id) {
            chosen.push(item);
        }
    }
    let names = Names::new(status, &status.approvals);
    let mut text = String::new();
    let mut failure: Option<CliError> = None;
    for item in &chosen {
        let request = Request::Decide {
            message: item.id,
            allow,
            note: note.clone(),
        };
        match daemon.perform(env, &request).await {
            Ok(_) => {
                let verb = if allow { "Allowed" } else { "Denied" };
                let mut done = format!("{verb} {}.", messages::summary(&names, item));
                if let Event::Message(message) = &item.event {
                    done += &when_back(status, &message.to.machine);
                }
                text += &success(env, &done);
                text.push('\n');
            }
            // Another screen may have answered one of them first.
            Err(error) => {
                failure = Some(error);
                break;
            }
        }
    }
    if !env.json && !text.is_empty() {
        env.print(&text)?;
    }
    match failure {
        Some(error) => Err(error),
        None if env.json => env.print_json(&Reply::Done).map(|()| exit::OK),
        None => Ok(exit::OK),
    }
}

/// A compact list for other views.
pub fn view(look: &Look, waiting: &[Item]) -> String {
    let rows: Vec<_> = waiting
        .iter()
        .filter_map(|item| {
            let Event::Message(message) = &item.event else {
                return None;
            };
            Some(vec![
                cell(Tone::Strong, short(item.id)),
                messages::sender(message, &item.machine).into(),
                message.to.to_string().into(),
                messages::preview(&item.event).into(),
            ])
        })
        .collect();
    let columns = [
        column("ID"),
        column("FROM"),
        column("FOR"),
        column("MESSAGE").flexible().optional(2),
    ];
    let hint = "Read them with `murmur approvals`, then allow or deny each ID.";
    table(look, &columns, &rows) + &look.hint(hint)
}
