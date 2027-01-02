//! `murmur clip`: the shared clipboard history.

use std::path::PathBuf;

use murmur_proto::{Attachment, ClipAsk, Event, Item, Reply, Request};

use super::{
    Outcome, files,
    messages::{self, Names},
    perform, send,
};
use crate::{
    CliError, Env,
    args::{Clip, Limit},
    daemon::Daemon,
    error::exit,
    ids::{attachments, matches, pick, short},
    look::{Look, Tone},
    table::{cell, column, table},
    text::bytes,
};

const RECENT: usize = 1000;

pub async fn run(env: &mut Env, command: Option<Clip>) -> Outcome {
    match command.unwrap_or(Clip::List(Limit { limit: 20 })) {
        Clip::List(limit) => list(env, limit.limit.into()).await,
        Clip::Copy { text, files } => copy(env, text, &files).await,
        Clip::Show { id: Some(id) } => show(env, &id).await,
        Clip::Show { id: None } => {
            let clip = newest(&mut Daemon::connect(env).await?).await?;
            let parts = clip
                .as_ref()
                .map_or(&[][..], |clip| attachments(&clip.event));
            match &clip {
                Some(clip) if env.json || matches!(clip.event, Event::ClipText(_)) => {
                    print(env, clip).await
                }
                _ => {
                    let listed = listed(&env.look(), parts);
                    env.print(&listed)?;
                    Ok(exit::OK)
                }
            }
        }
        Clip::Remove { part } => remove(env, part).await,
        Clip::Clear => {
            let clear = Request::Clip(ClipAsk::Clear);
            perform(env, &clear, "The shared clipboard is empty.").await
        }
        Clip::Save { id, folder } => {
            let folder = files::folder(env, &folder.to)?;
            let mut daemon = Daemon::connect(env).await?;
            let clip = find(&mut daemon, &id).await?;
            let hashes: Vec<_> = attachments(&clip.event)
                .iter()
                .map(|file| file.hash)
                .collect();
            if hashes.is_empty() {
                return Err(CliError::NoFiles(short(clip.id)));
            }
            files::save(env, &mut daemon, &hashes, &folder).await
        }
    }
}

fn is_clip(item: &Item) -> bool {
    matches!(item.event, Event::ClipText(_) | Event::ClipFiles(_))
}

/// Leaves only the newest of the same clip several times after each other. Newest first.
fn once() -> impl FnMut(&Item) -> bool {
    let mut newer: Option<Item> = None;
    move |item| {
        if !is_clip(item) {
            return false;
        }
        let is_known = newer.as_ref().is_some_and(|newer| newer.repeats(item));
        newer = Some(item.clone());
        !is_known
    }
}

async fn find(daemon: &mut Daemon, typed: &str) -> Result<Item, CliError> {
    let found = daemon
        .search(RECENT, |item| is_clip(item) && matches(typed, item.id))
        .await?;
    pick(typed, &found.items, "murmur clip").cloned()
}

/// What you copied last, which the next paste gives.
async fn newest(daemon: &mut Daemon) -> Result<Option<Item>, CliError> {
    let is_own = |item: &Item| is_clip(item) && item.other_human.is_none();
    let found = daemon.search(1, is_own).await?;
    Ok(found.items.into_iter().next())
}

/// The parts with the numbers that `murmur clip remove` takes.
fn listed(look: &Look, parts: &[Attachment]) -> String {
    if parts.is_empty() {
        return "The shared clipboard is empty.\n".into();
    }
    let rows: Vec<_> = (1..)
        .zip(parts)
        .map(|(number, part): (usize, _)| {
            vec![
                cell(Tone::Strong, number.to_string()),
                if part.is_text() { "text" } else { "file" }.into(),
                bytes(part.size).into(),
                messages::file_name(part).into(),
            ]
        })
        .collect();
    let columns = [
        column("PART"),
        column("KIND"),
        column("SIZE").optional(1),
        column("CONTENT").flexible(),
    ];
    table(look, &columns, &rows)
        + &look
            .hint("Take one out with `murmur clip remove <part>`, or all with `murmur clip clear`.")
}

async fn remove(env: &mut Env, part: usize) -> Outcome {
    let clip = newest(&mut Daemon::connect(env).await?).await?;
    let parts = clip
        .as_ref()
        .map_or(&[][..], |clip| attachments(&clip.event));
    let Some(chosen) = part.checked_sub(1).and_then(|at| parts.get(at)) else {
        return Err(CliError::UnknownItem {
            id: part.to_string(),
            list: "murmur clip show",
        });
    };
    let hash = chosen.hash;
    let done = format!("Removed: {}", messages::file_name(chosen));
    perform(env, &Request::Clip(ClipAsk::Remove { hash }), &done).await
}

async fn list(env: &mut Env, limit: usize) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let found = match env.json {
        // A program gets each copy.
        true => daemon.search(limit, is_clip).await?,
        false => daemon.search(limit, once()).await?,
    };
    if env.json {
        env.print_json(&Reply::Items { items: found.items })?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let text = if found.items.is_empty() {
        "No clips yet. Share text with `murmur clip copy <text>`, or a file with \
         `murmur clip copy --file <path>`."
            .into()
    } else {
        view(&look, &found.items)
            + &look.hint("Print one with `murmur clip show <id>`, or save its files with `save`.")
    };
    env.print(&text)?;
    Ok(exit::OK)
}

fn view(look: &Look, items: &[Item]) -> String {
    let rows: Vec<_> = items
        .iter()
        .map(|item| {
            let kind = match &item.event {
                Event::ClipFiles(files) if files.is_empty() => "cleared".into(),
                Event::ClipFiles(files) => Attachment::counted(files),
                _ => "text".into(),
            };
            vec![
                cell(Tone::Strong, short(item.id)),
                cell(Tone::Quiet, look.time(item.timestamp.millis)),
                item.machine.as_str().into(),
                kind.into(),
                messages::preview(&item.event).into(),
            ]
        })
        .collect();
    let columns = [
        column("ID"),
        column("TIME").optional(1),
        column("FROM").optional(3),
        column("KIND").optional(2),
        column("CONTENT").flexible(),
    ];
    table(look, &columns, &rows)
}

async fn copy(env: &mut Env, text: Option<String>, paths: &[PathBuf]) -> Outcome {
    let request = if paths.is_empty() {
        let text = match text {
            Some(text) if text != "-" => text,
            _ => env.read_text()?,
        };
        if text.is_empty() {
            return Err(CliError::NothingToSend);
        }
        Request::CopyText { text }
    } else {
        Request::CopyFiles {
            files: send::files(env, paths)?,
        }
    };
    perform(env, &request, "Shared with your machines.").await
}

async fn show(env: &mut Env, id: &str) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let clip = find(&mut daemon, id).await?;
    print(env, &clip).await
}

async fn print(env: &mut Env, clip: &Item) -> Outcome {
    if env.json {
        env.print_json(clip)?;
        return Ok(exit::OK);
    }
    match &clip.event {
        // Another program gets the exact text. A terminal would act on it.
        Event::ClipText(text) if env.width.is_none() => env.write_raw(text.as_bytes())?,
        Event::ClipText(text) => {
            env.write_raw((crate::text::clean_lines(text) + "\n").as_bytes())?;
        }
        _ => {
            let names = Names::new(&Daemon::connect(env).await?.status().await?, &[]);
            let block = messages::block(&env.look(), &names, clip, true);
            env.print(&block)?;
        }
    }
    Ok(exit::OK)
}
