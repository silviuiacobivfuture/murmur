//! `murmur messages`: takes back, changes or sends again what the Human wrote, by the
//! same rules as on the screens.

use murmur_client::ClientError;
use murmur_proto::{Delivery, EntryId, Event, Failure, Item, Message, MessageAsk, Request, Sender};

use super::{Outcome, changes::by_hand, finish, send::deliver};
use crate::{CliError, Env, args::Messages, daemon::Daemon, ids::pick};

/// How many messages are looked through for the ID.
const RECENT: usize = 1000;
/// Copies of one message to a group are written at almost the same moment.
const SAME_SEND_MILLIS: u64 = 1000;

pub async fn run(env: &mut Env, command: Messages) -> Outcome {
    // The Human's messages skip approval, so an agent must not write or change any.
    if env.inside_claude {
        by_hand(env)?;
    }
    let (Messages::Edit { message: typed, .. }
    | Messages::TakeBack { message: typed }
    | Messages::Again { message: typed }) = &command;
    let mut daemon = Daemon::connect(env).await?;
    let found = daemon
        .search(RECENT, |item| message(item).is_some())
        .await?
        .items;
    let item = pick(typed, &found, "murmur history")?;
    let copies = copies(item, &found)?;
    let ids = |is_meant: fn(&Item) -> bool| -> Vec<EntryId> {
        let meant = copies.iter().filter(|one| is_meant(one));
        meant.map(|one| one.id).collect()
    };
    let (waiting, failed) = (ids(waits), ids(has_failed));
    match command {
        Messages::TakeBack { .. } => {
            if waiting.is_empty() {
                return Err(match failed.is_empty() {
                    true => arrived(),
                    false => refused(
                        "message.ended",
                        "this message does not wait any more",
                        "it was not delivered, so no agent gets it",
                        "nothing is left to do; `murmur messages again <id>` sends it again",
                    ),
                });
            }
            let ask = MessageAsk::TakeBack { messages: waiting };
            let reply = daemon.request(env, &Request::Messages(ask)).await?;
            finish(
                env,
                &reply,
                "Took back the message. The agent never sees it.",
            )
        }
        Messages::Again { .. } => {
            if failed.is_empty() {
                return Err(match waiting.is_empty() {
                    true => arrived(),
                    false => refused(
                        "message.waits",
                        "this message is still on its way",
                        "to send it again would give the agent the same text twice",
                        "wait for it, change it with `murmur messages edit <id>`, or stop it with \
                         `murmur messages take-back <id>`",
                    ),
                });
            }
            again(env, &mut daemon, failed, None).await
        }
        Messages::Edit { text, .. } => {
            let open = if waiting.is_empty() { failed } else { waiting };
            if open.is_empty() {
                return Err(arrived());
            }
            let text = match text {
                Some(text) if text != "-" => text,
                _ => env.read_text()?,
            };
            if text.trim().is_empty() {
                return Err(CliError::NothingToSend);
            }
            again(env, &mut daemon, open, Some(text)).await
        }
    }
}

async fn again(
    env: &mut Env,
    daemon: &mut Daemon,
    messages: Vec<EntryId>,
    text: Option<String>,
) -> Outcome {
    let ask = MessageAsk::Again { messages, text };
    deliver(env, daemon, &Request::Messages(ask)).await
}

fn message(item: &Item) -> Option<&Message> {
    match &item.event {
        Event::Message(message) | Event::ToSubagent { message, .. } => Some(message),
        _ => None,
    }
}

/// Before any agent has it.
fn waits(item: &Item) -> bool {
    !item.taken_back && item.state.is_some_and(|state| !state.is_final())
}

fn has_failed(item: &Item) -> bool {
    item.taken_back || matches!(item.state, Some(Delivery::Expired | Delivery::Rejected))
}

/// The message, with those to the others of its group that were sent together with it.
fn copies<'a>(item: &'a Item, all: &'a [Item]) -> Result<Vec<&'a Item>, CliError> {
    let own = message(item).filter(|one| one.from == Sender::User && item.other_human.is_none());
    let Some(own) = own else {
        return Err(refused(
            "message.gone",
            "you did not write this message",
            "only who wrote a message can change it or take it back",
            "choose one of your own in `murmur history`; to stop a message of an agent, use \
             `murmur approvals deny <id>`",
        ));
    };
    if own.group.is_none() {
        return Ok(vec![item]);
    }
    let is_copy = |other: &&Item| {
        let near = other.timestamp.millis.abs_diff(item.timestamp.millis) <= SAME_SEND_MILLIS;
        near && other.id.author == item.id.author
            && message(other).is_some_and(|it| {
                it.from == own.from
                    && it.group == own.group
                    && it.text == own.text
                    && it.attachments == own.attachments
                    && it.reply_to == own.reply_to
            })
    };
    Ok(all.iter().filter(is_copy).collect())
}

fn refused(code: &str, message: &str, why: &str, fix: &str) -> CliError {
    CliError::Client(ClientError::Refused(Failure {
        code: code.into(),
        message: message.into(),
        why: why.into(),
        fix: fix.into(),
    }))
}

fn arrived() -> CliError {
    refused(
        "message.arrived",
        "the agent has this message already",
        "an agent that read a message cannot forget it",
        "write another message that says what is different",
    )
}
