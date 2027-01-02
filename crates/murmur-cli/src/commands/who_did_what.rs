//! `murmur history --tasks`: what each agent did to tasks, by day. The same as "Who did
//! what" on the screens.

use murmur_core::{Address, Timestamp};
use murmur_proto::{FindAsk, Past, PastBy, PastKind, PastLine, Reply, Request};

use super::{NO_ROOM, Outcome};
use crate::{
    CliError, Env,
    daemon::Daemon,
    error::exit,
    look::Look,
    text::{clean, indent},
};

/// `typed` is an agent. Without one it is about everybody.
pub async fn show(
    env: &mut Env,
    daemon: &mut Daemon,
    typed: Option<&str>,
    before: Option<Timestamp>,
    limit: u16,
) -> Outcome {
    let agent: Option<Address> = typed.map(str::parse).transpose()?;
    let request = Request::Find(FindAsk::Past {
        kind: Some(PastKind::Task),
        agent: agent.clone(),
        before,
        limit,
    });
    let past = match daemon.request(env, &request).await? {
        Reply::Past(past) => past,
        _ => return Err(CliError::UnexpectedReply),
    };
    if env.json {
        env.print_json(&Reply::Past(past))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let mut text = by_day(&look, &past);
    if text.is_empty() {
        text = match (&agent, past.next) {
            _ if daemon.status().await?.room.is_none() => NO_ROOM.into(),
            (_, Some(_)) => "Nothing was found so far.".into(),
            _ if before.is_some() => "There is nothing older.".into(),
            (Some(agent), None) => format!("{agent} did nothing to tasks in this room yet."),
            (None, None) => "Nothing was done to tasks in this room yet.".into(),
        };
    }
    if let Some(Timestamp { millis, counter }) = past.next {
        let whose = agent.map_or_else(String::new, |agent| format!(" {agent}"));
        let older = format!("Older: murmur history --tasks{whose} --before {millis}.{counter}");
        text += &format!("\n{}", look.hint(&older));
    }
    env.print(&text)?;
    Ok(exit::OK)
}

/// Newest last, next to the prompt, as in the rest of the history.
fn by_day(look: &Look, past: &Past) -> String {
    let lines: Vec<_> = past.lines.iter().rev().collect();
    let day = |line: &PastLine| look.day(line.at.millis);
    let mut text = String::new();
    for some in lines.chunk_by(|one, next| day(one) == day(next)) {
        if !text.is_empty() {
            text.push('\n');
        }
        text += &look.heading(&day(some[0]));
        for one in some {
            text += &line(look, one);
        }
    }
    text
}

fn line(look: &Look, one: &PastLine) -> String {
    let who = match &one.by {
        PastBy::You => "You".to_owned(),
        PastBy::Murmur => "murmur".into(),
        PastBy::Agent { agent } => agent.to_string(),
        PastBy::Other { name } => clean(name),
    };
    let mut text = format!("{}  {who} {}", look.clock(one.at.millis), clean(&one.what));
    if let Some(task) = &one.task {
        text += &format!("  {}", clean(task));
    }
    let note = clean(&one.note);
    if !note.trim().is_empty() {
        text += &format!(": {}", note.trim());
    }
    indent(&text, 2, look.width)
}
