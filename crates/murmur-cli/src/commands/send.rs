//! `murmur send`.

use std::{fs, path::PathBuf};

use murmur_core::Recipient;
use murmur_proto::{Delivery, EntryId, Reply, Request, Sender, Sent};

use super::{Outcome, show_state};
use crate::{
    CliError, Env, args,
    daemon::Daemon,
    error::exit,
    ids::{matches, parse_full},
    look::delivery_state,
};

/// How many recent entries a short ID is looked up in.
const RECENT: usize = 1000;

pub async fn run(env: &mut Env, args: args::Send) -> Outcome {
    let to: Recipient = args.to.parse()?;
    let from = match &args.sender {
        Some(name) => Sender::Agent(name.parse()?),
        // The user's own messages skip approval, so an agent must not send any.
        None if env.inside_claude => return Err(CliError::UnnamedAgent),
        None => Sender::User,
    };
    let files = files(env, &args.files)?;
    let mut daemon = Daemon::connect(env).await?;
    let text = match args.text {
        Some(text) if text != "-" => text,
        None if !files.is_empty() => String::new(),
        _ => env.read_text()?,
    };
    if text.trim().is_empty() && files.is_empty() {
        return Err(CliError::NothingToSend);
    }
    let reply_to = match args.reply_to {
        Some(id) => Some(find(&mut daemon, &id).await?),
        None => None,
    };
    let request = Request::Send {
        from,
        to,
        text,
        files,
        reply_to,
        why: args.why.unwrap_or_default(),
        next: String::new(),
        together: args.sender.is_none() && !args.ask_each,
    };
    let Reply::Sent { messages } = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let failed = |sent: &Sent| matches!(sent.state, Delivery::Rejected | Delivery::Expired);
    let code = if messages.iter().any(failed) {
        exit::FAILED
    } else {
        exit::OK
    };
    if env.json {
        env.print_json(&Reply::Sent { messages })?;
    } else {
        let lines: Vec<_> = messages.iter().map(|sent| line(env, sent)).collect();
        env.print(&lines.join("\n"))?;
    }
    Ok(code)
}

fn line(env: &Env, sent: &Sent) -> String {
    let machine = &sent.to.machine;
    let meaning = match sent.state {
        Delivery::Queued => format!("it goes out when {machine} is reachable"),
        Delivery::Received => "the agent reads it on its next turn".into(),
        Delivery::Ready => "the agent is being woken".into(),
        Delivery::AwaitingApproval => format!("someone must allow it on {machine}"),
        Delivery::Delivered => "the agent has it".into(),
        Delivery::Rejected => "its receive policy blocks messages".into(),
        Delivery::Expired => "it was not delivered in time".into(),
    };
    let state = show_state(env, delivery_state(sent.state));
    format!("{state}  {}: {meaning}", sent.to)
}

/// Checks files here, where relative paths and mistakes make sense.
pub fn files(env: &Env, paths: &[PathBuf]) -> Result<Vec<PathBuf>, CliError> {
    let check = |path: &PathBuf| {
        let full = env.absolute(path);
        let problem = |detail: String| CliError::File {
            path: path.clone(),
            detail,
        };
        let metadata = fs::metadata(&full).map_err(|error| problem(error.to_string()))?;
        if metadata.is_dir() {
            return Err(problem(
                "it is a folder; pack it into one file first".into(),
            ));
        }
        if !metadata.is_file() {
            return Err(problem("it is not a regular file".into()));
        }
        if full.to_str().is_none() {
            return Err(problem("its name is not valid UTF-8 text".into()));
        }
        Ok(full)
    };
    paths.iter().map(check).collect()
}

async fn find(daemon: &mut Daemon, typed: &str) -> Result<EntryId, CliError> {
    if let Some(id) = parse_full(typed) {
        return Ok(id);
    }
    let found = daemon
        .search(RECENT, |item| matches(typed, item.id))
        .await?;
    crate::ids::pick(typed, &found.items, "murmur history").map(|item| item.id)
}
