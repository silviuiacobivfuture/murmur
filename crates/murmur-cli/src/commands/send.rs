//! `murmur send`.

use std::{fs, path::PathBuf, time::Duration};

use murmur_core::{Label, Recipient};
use murmur_proto::{Delivery, EntryId, Hold, MachineInfo, Reply, Request, Sender, Sent, group_of};
use tokio::time::{Instant, sleep};

use super::{Outcome, finish, show_state, subagents};
use crate::{
    CliError, Env, args,
    daemon::Daemon,
    error::exit,
    ids::{matches, parse_full},
    look::{delivery_state, hold_state},
};

/// How many recent entries a short ID is looked up in.
const RECENT: usize = 1000;
/// How many entries are read to see what became of a message.
const LATEST: u16 = 50;
const CONFIRMED_WITHIN: Duration = Duration::from_secs(2);
/// Nearby machines confirm within a few milliseconds, others take longer.
const FIRST_PAUSE: Duration = Duration::from_millis(4);
const LONGEST_PAUSE: Duration = Duration::from_millis(50);

pub async fn run(env: &mut Env, args: args::Send) -> Outcome {
    if let Some(subagent) = &args.aside.to_subagent {
        return subagents::tell(env, &args, subagent).await;
    }
    // The key of a project is written in capital letters elsewhere.
    let to: Recipient = match args.to.strip_prefix('@') {
        Some(group) => format!("@{}", group_of(group)).parse()?,
        None => args.to.parse()?,
    };
    let from = match &args.sender {
        Some(name) => Sender::Agent(name.parse()?),
        // The Human's own messages skip approval, so an agent must not send any.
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
    deliver(env, &mut daemon, &request).await
}

/// Sends it, and says what became of it.
pub async fn deliver(env: &mut Env, daemon: &mut Daemon, request: &Request) -> Outcome {
    let mut messages = match daemon.request(env, request).await? {
        Reply::Sent { messages } => messages,
        waits @ Reply::ChangeWaits { .. } => return finish(env, &waits, ""),
        _ => return Err(CliError::UnexpectedReply),
    };
    let away = settle(daemon, &mut messages).await;
    let failed = |sent: &Sent| matches!(sent.state, Delivery::Rejected | Delivery::Expired);
    let code = if messages.iter().any(failed) {
        exit::FAILED
    } else {
        exit::OK
    };
    // Without it, the state alone has to do.
    let status = daemon.status().await.ok();
    if env.json {
        env.print_json(&Reply::Sent { messages })?;
    } else {
        let lines: Vec<_> = messages
            .iter()
            .map(|sent| {
                let status = status.as_ref();
                match status.and_then(|status| status.hold(&sent.to, sent.state)) {
                    Some(hold) => held(env, sent, hold),
                    None => {
                        let is_away = away.contains(&sent.to.machine);
                        let until = status.and_then(|s| s.waits_for_version(&sent.to.machine));
                        line(env, sent, is_away, until)
                    }
                }
            })
            .collect();
        let mut text = lines.join("\n");
        if code == exit::OK && is_human(request) && env.width.is_some() {
            let look = env.look();
            text += &format!(
                "\n{}",
                look.hint("`murmur watch` shows the answer when it comes.")
            );
        }
        env.print(&text)?;
    }
    Ok(code)
}

fn is_human(request: &Request) -> bool {
    matches!(
        request,
        Request::Send {
            from: Sender::User,
            ..
        }
    )
}

/// Waits a moment for machines that are online to confirm, so that what is shown
/// is what happened. Returns the machines that are offline, or have another version
/// and confirm nothing until that changed.
pub(super) async fn settle(daemon: &mut Daemon, messages: &mut [Sent]) -> Vec<Label> {
    let is_queued = |sent: &Sent| sent.state == Delivery::Queued;
    if !messages.iter().any(is_queued) {
        return Vec::new();
    }
    let Ok(status) = daemon.status().await else {
        return Vec::new();
    };
    let is_away = |machine: &&MachineInfo| {
        !machine.is_this && (!machine.online || status.waits_for_version(&machine.name).is_some())
    };
    let away = status.machines.iter().filter(is_away);
    let away: Vec<_> = away.map(|machine| machine.name.clone()).collect();
    let deadline = Instant::now() + CONFIRMED_WITHIN;
    let mut pause = FIRST_PAUSE;
    while Instant::now() < deadline
        && messages
            .iter()
            .any(|sent| is_queued(sent) && !away.contains(&sent.to.machine))
    {
        sleep(pause).await;
        pause = (pause * 3 / 2).min(LONGEST_PAUSE);
        let Ok(items) = daemon.history(None, LATEST).await else {
            break;
        };
        for sent in messages.iter_mut() {
            let item = items.iter().find(|item| item.id == sent.id);
            if let Some(state) = item.and_then(|item| item.state) {
                sent.state = state;
            }
        }
    }
    away
}

fn held(env: &Env, sent: &Sent, hold: Hold) -> String {
    let meaning = match hold {
        Hold::Claude => "its Claude is closed, and gets it when it is opened again".into(),
        Hold::Machine => format!("{} went away, and gets it when it is back", sent.to.machine),
    };
    let state = show_state(env, hold_state(hold));
    format!("{state}  {}: {meaning}", sent.to)
}

fn line(env: &Env, sent: &Sent, away: bool, until: Option<String>) -> String {
    let machine = &sent.to.machine;
    let meaning = match sent.state {
        Delivery::Queued if until.is_some() => format!(
            "it waits {}; see `murmur machines`",
            until.unwrap_or_default()
        ),
        Delivery::Queued if away => {
            format!("{machine} is offline, and gets it when it is back")
        }
        Delivery::Queued => {
            format!("{machine} has not confirmed it yet; `murmur history` shows when it has")
        }
        Delivery::Received => "the agent reads it on its next turn".into(),
        Delivery::Ready => "the agent is being woken".into(),
        Delivery::AwaitingApproval => format!("somebody must allow it on {machine}"),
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
        if !metadata.is_file() && !metadata.is_dir() {
            return Err(problem("it is no regular file or folder".into()));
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
