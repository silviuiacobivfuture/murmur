//! `murmur history` and `murmur inbox`.

use murmur_core::{Label, Timestamp};
use murmur_proto::{Delivery, Event, FindAsk, Item, MIN_FIND, Reply, Request};

use super::{
    NO_ROOM, Outcome,
    messages::{Names, block, is_visible},
    who_did_what,
};
use crate::{CliError, Env, args, daemon::Daemon, error::exit, text::clean};

pub async fn run(env: &mut Env, args: args::History) -> Outcome {
    let before = args.before.as_deref().map(position).transpose()?;
    let mut daemon = Daemon::connect(env).await?;
    let limit = args.limit.limit;
    if let Some(words) = &args.find {
        return find(env, &mut daemon, words, before, &args).await;
    }
    if let Some(agent) = &args.tasks {
        return who_did_what::show(env, &mut daemon, agent.as_deref(), before, limit).await;
    }
    let items = daemon.history(before, limit).await?;
    if env.json {
        env.print_json(&Reply::Items { items })?;
        return Ok(exit::OK);
    }
    let more = (items.len() >= usize::from(limit))
        .then(|| items.last().map(|item| item.timestamp))
        .flatten();
    let look = env.look();
    let status = daemon.status().await?;
    let names = Names::new(&status, &items);
    // Newest last, next to the prompt, as in a conversation.
    let blocks: Vec<_> = items
        .iter()
        .rev()
        .filter(|item| is_visible(item))
        .map(|item| block(&look, &names, item, args.full))
        .collect();
    let mut text = joined(&blocks);
    if blocks.is_empty() && before.is_none() {
        text = if status.room.is_none() {
            NO_ROOM.into()
        } else {
            "Nothing has happened in this room yet. Send a first message with \
             `murmur send <agent@machine> <text>`."
                .into()
        };
    } else if blocks.is_empty() && more.is_none() {
        text = "There is nothing older.".into();
    }
    if let Some(Timestamp { millis, counter }) = more {
        text += &format!(
            "\n{}",
            look.hint(&format!(
                "Older: murmur history --before {millis}.{counter}"
            ))
        );
    }
    env.print(&text)?;
    Ok(exit::OK)
}

/// What has all of these words, as the search on the screens finds it.
async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    words: &str,
    before: Option<Timestamp>,
    args: &args::History,
) -> Outcome {
    let words = words.trim();
    if words.chars().count() < MIN_FIND {
        return Err(CliError::Usage {
            message: "the words to find are too short".into(),
            fix: format!("give at least {MIN_FIND} letters, such as --find \"price list\""),
        });
    }
    let request = Request::Find(FindAsk::Words {
        text: words.into(),
        before,
        limit: args.limit.limit,
    });
    let found = match daemon.request(env, &request).await? {
        Reply::Found(found) => found,
        _ => return Err(CliError::UnexpectedReply),
    };
    if env.json {
        env.print_json(&Reply::Found(found))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let status = daemon.status().await?;
    let names = Names::new(&status, &found.items);
    let blocks = found.items.iter().rev();
    let blocks: Vec<_> = blocks
        .map(|item| block(&look, &names, item, args.full))
        .collect();
    let tasks = found
        .tasks
        .iter()
        .map(|task| format!("{}  {}\n", clean(&task.key), clean(&task.title)));
    let mut text: String = tasks.collect();
    if !text.is_empty() && !blocks.is_empty() {
        text.push('\n');
    }
    text += &joined(&blocks);
    if text.is_empty() {
        text = match found.next {
            Some(_) => "Nothing was found so far.".into(),
            None => "Nothing was found. All of your words have to be in it.".into(),
        };
    }
    if let Some(Timestamp { millis, counter }) = found.next {
        let words = quoted(words);
        let older = format!("Older: murmur history --find {words} --before {millis}.{counter}");
        text += &format!("\n{}", look.hint(&older));
    }
    env.print(&text)?;
    Ok(exit::OK)
}

/// For a command that somebody copies into a shell.
fn quoted(words: &str) -> String {
    format!("'{}'", words.replace('\'', "'\\''"))
}

/// An empty line sets off entries with a text; short events follow each other.
fn joined(blocks: &[String]) -> String {
    let is_long = |block: &str| block.lines().count() > 1;
    let mut text = String::new();
    let mut before_long = false;
    for (index, block) in blocks.iter().enumerate() {
        let long = is_long(block);
        if index > 0 && (long || before_long) {
            text.push('\n');
        }
        text += block;
        before_long = long;
    }
    text
}

fn position(text: &str) -> Result<Timestamp, CliError> {
    let parse = || {
        let (millis, counter) = text.split_once('.').unwrap_or((text, "0"));
        Some(Timestamp {
            millis: millis.parse().ok()?,
            counter: counter.parse().ok()?,
        })
    };
    parse().ok_or_else(|| CliError::Usage {
        message: format!("{text:?} is not a position in the history"),
        fix: "copy the command from the end of `murmur history`".into(),
    })
}

pub async fn inbox(env: &mut Env, args: args::Inbox) -> Outcome {
    let agent: Option<Label> = args.agent.as_deref().map(str::parse).transpose()?;
    let mut daemon = Daemon::connect(env).await?;
    let status = daemon.status().await?;
    let here = status.machines.iter().find(|m| m.is_this).map(|m| m.id);
    let wanted = |item: &Item| match &item.event {
        Event::Message(message) => {
            // The key stays the same when a machine is renamed.
            Some(message.machine) == here
                && agent
                    .as_ref()
                    .is_none_or(|agent| *agent == message.to.agent)
                && (args.all || item.state.is_none_or(|state| !state.is_final()))
        }
        _ => false,
    };
    let found = daemon.search(args.limit.limit.into(), wanted).await?;
    if env.json {
        env.print_json(&Reply::Items { items: found.items })?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let names = Names::new(&status, &found.items);
    let blocks: Vec<_> = found
        .items
        .iter()
        .rev()
        .map(|item| block(&look, &names, item, false))
        .collect();
    let mut text = joined(&blocks);
    if status.room.is_none() {
        text = NO_ROOM.into();
    } else if blocks.is_empty() {
        let who = agent.map_or("agents on this machine".into(), String::from);
        text = if args.all {
            format!("There are no messages for {who}.")
        } else {
            format!(
                "No messages are waiting for {who}. `murmur inbox --all` also shows delivered ones."
            )
        };
    } else if found
        .items
        .iter()
        .any(|item| item.state == Some(Delivery::AwaitingApproval))
    {
        text += &format!(
            "\n{}",
            look.hint("Answer waiting messages with `murmur approvals allow <id>` or `deny <id>`.")
        );
    }
    if found.gave_up {
        let note = "Only the most recent part of the history was searched.";
        text += &format!("\n{}", look.hint(note));
    }
    env.print(&text)?;
    Ok(exit::OK)
}
