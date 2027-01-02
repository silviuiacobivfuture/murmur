//! `murmur person`: writing to other people, and not to agents.

mod lend;

use std::path::{Path, PathBuf};

use murmur_core::{Label, Named, check_name};
use murmur_proto::{
    EntryId, PERSON_LINES, PeopleAsk, PeopleReply, PersonLine, PersonState, Reply, Request,
};

use super::{Outcome, files, finish, messages::file_name, send};
pub use lend::{card, say_no};

use crate::{
    CliError, Env,
    args::Person,
    daemon::Daemon,
    error::exit,
    ids::{matches, parse_full, short, short_hash},
    look::{Look, State, Tone},
    text::{clean_lines, indent},
};

pub async fn run(env: &mut Env, command: Person) -> Outcome {
    match command {
        Person::Write {
            person,
            text,
            files,
            reply_to,
        } => write(env, &person, text, &files, reply_to).await,
        Person::Read {
            person,
            limit,
            peek,
            save,
        } => read(env, &person, limit, peek, save.as_deref()).await,
        Person::Block { person, yes } => {
            let who = check_name(Named::Human, &person)?;
            env.confirm(&format!("Get no message from {who} any more?"), yes.yes)?;
            let done = format!(
                "You get nothing from {who} now, and they are not told. What they write waits. \
                 `murmur person unblock {who}` brings it."
            );
            block(env, who, true, &done).await
        }
        Person::Unblock { person } => {
            let who = check_name(Named::Human, &person)?;
            let done = format!("You get what {who} writes again.");
            block(env, who, false, &done).await
        }
        Person::AskAgent { person, why, time } => lend::ask(env, &person, why, time.0).await,
        Person::Requests => lend::list(env).await,
        Person::Lend {
            id,
            agent,
            level,
            time,
            trust,
            yes,
        } => {
            let trusted = trust.iter().map(|word| word.danger()).collect();
            let limits = (level.level(), time.map(|time| time.0), trusted);
            lend::lend(env, &id, &agent, limits, yes.yes).await
        }
        Person::Refuse { id, why } => lend::refuse(env, &id, why).await,
        Person::End { id } => lend::end(env, &id).await,
        Person::Agent { id, text } => lend::agent(env, &id, text).await,
    }
}

async fn block(env: &mut Env, who: Label, blocked: bool, done: &str) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::People(PeopleAsk::Block { who, blocked });
    let reply = daemon.perform(env, &request).await?;
    finish(env, &reply, done)
}

async fn write(
    env: &mut Env,
    person: &str,
    text: Option<String>,
    paths: &[PathBuf],
    reply_to: Option<String>,
) -> Outcome {
    let to = check_name(Named::Human, person)?;
    let files = send::files(env, paths)?;
    let text = match text {
        Some(text) if text != "-" => text,
        None if !files.is_empty() => String::new(),
        _ => env.read_text()?,
    };
    if text.trim().is_empty() && files.is_empty() {
        return Err(CliError::NothingToSend);
    }
    let mut daemon = Daemon::connect(env).await?;
    let reply_to = match reply_to {
        Some(typed) => Some(find(env, &mut daemon, &to, &typed).await?),
        None => None,
    };
    let request = Request::People(PeopleAsk::Write {
        to: to.clone(),
        text,
        files,
        reply_to,
    });
    let reply = daemon.perform(env, &request).await?;
    let Reply::People(PeopleReply::Written { .. }) = &reply else {
        return Err(CliError::UnexpectedReply);
    };
    if env.json {
        env.print_json(&reply)?;
        return Ok(exit::OK);
    }
    let status = daemon.status().await?;
    let human = status
        .humans
        .iter()
        .find(|human| human.name.as_ref() == Some(&to));
    let is_outdated = human.is_some_and(|human| human.chat.as_ref().is_some_and(|c| c.is_outdated));
    let machines = human.map_or(&[][..], |human| &human.machines);
    let is_there = status
        .machines
        .iter()
        .any(|machine| machine.online && machines.contains(&machine.name));
    env.print(&match (is_outdated, is_there) {
        (true, _) => format!(
            "Written to {to}. Their murmur is too old to show it. They see it after they \
             update murmur."
        ),
        (false, true) => {
            format!("Written to {to}. `murmur person read {to}` shows if they read it.")
        }
        (false, false) => {
            format!("Written to {to}. They are not reachable now. They get it when they are back.")
        }
    })?;
    Ok(exit::OK)
}

async fn page(
    env: &mut Env,
    daemon: &mut Daemon,
    with: &Label,
    limit: u16,
) -> Result<(Reply, Vec<PersonLine>, bool), CliError> {
    let request = Request::People(PeopleAsk::Talk {
        with: with.clone(),
        before: None,
        limit,
    });
    let reply = daemon.perform(env, &request).await?;
    match &reply {
        Reply::People(PeopleReply::Talk { lines, more }) => {
            let (lines, more) = (lines.clone(), *more);
            Ok((reply, lines, more))
        }
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn find(
    env: &mut Env,
    daemon: &mut Daemon,
    with: &Label,
    typed: &str,
) -> Result<EntryId, CliError> {
    if let Some(id) = parse_full(typed) {
        return Ok(id);
    }
    let (_, lines, _) = page(env, daemon, with, PERSON_LINES).await?;
    let mut found = lines.iter().filter(|line| matches(typed, line.id));
    match (found.next(), found.next()) {
        (Some(line), None) => Ok(line.id),
        (Some(_), Some(_)) => Err(CliError::AmbiguousItem(typed.into())),
        (None, _) => Err(CliError::UnknownItem {
            id: typed.into(),
            list: "murmur person read",
        }),
    }
}

async fn read(env: &mut Env, person: &str, limit: u16, peek: bool, save: Option<&Path>) -> Outcome {
    let with = check_name(Named::Human, person)?;
    let folder = save.map(|path| files::folder(env, path)).transpose()?;
    let mut daemon = Daemon::connect(env).await?;
    let (reply, lines, more) = page(env, &mut daemon, &with, limit).await?;
    if env.json {
        env.print_json(&reply)?;
    } else {
        let text = view(&env.look(), &with, &lines, more);
        env.print(&text)?;
    }
    if !peek && lines.iter().any(|line| !line.is_yours) {
        let seen = Request::People(PeopleAsk::Seen { with });
        daemon.perform(env, &seen).await?;
    }
    let Some(folder) = folder else {
        return Ok(exit::OK);
    };
    let files = lines.iter().flat_map(|line| &line.attachments);
    let mut hashes: Vec<_> = files.map(|file| file.hash).collect();
    hashes.sort_unstable();
    hashes.dedup();
    files::save(env, &mut daemon, &hashes, &folder).await
}

pub fn state(state: PersonState) -> State {
    match state {
        PersonState::Waits => ("○", "not there yet", Tone::Warn),
        PersonState::Arrived => ("✓", "delivered", Tone::Quiet),
        PersonState::Read => ("✓", "read", Tone::Good),
    }
}

/// Oldest first, as in a chat.
fn view(look: &Look, with: &Label, lines: &[PersonLine], more: bool) -> String {
    if lines.is_empty() {
        return look.commands(
            Tone::Plain,
            &format!("No messages with {with} yet. Write one with `murmur person write {with}`."),
        );
    }
    let mut text = String::new();
    if more {
        text += &look.hint("There are older ones. `--limit` shows up to 100.");
        text.push('\n');
    }
    for line in lines.iter().rev() {
        let who = match line.is_yours {
            true => "You",
            false => with.as_str(),
        };
        let mut title = format!(
            "{}  {}  {}",
            look.paint(Tone::Strong, who),
            look.paint(Tone::Quiet, &look.time(line.at.millis)),
            look.paint(Tone::Quiet, &short(line.id)),
        );
        if line.is_yours {
            let (symbol, word, tone) = state(line.state);
            title += &format!("  {}", look.paint(tone, &format!("{symbol} {word}")));
        }
        text += &format!("{title}\n");
        if let Some(answered) = line.reply_to {
            text += &format!("  Answers {}\n", short(answered));
        }
        if !line.text.trim().is_empty() {
            text += &indent(&clean_lines(&line.text), 2, look.width);
        }
        for file in &line.attachments {
            text += &format!("  File: {} ({})\n", file_name(file), short_hash(&file.hash));
        }
        text.push('\n');
    }
    text.truncate(text.trim_end().len());
    text
}
