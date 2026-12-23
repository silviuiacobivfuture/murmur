//! `murmur clip`: the shared clipboard history.

use std::path::PathBuf;

use murmur_proto::{Event, Item, Reply, Request};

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
    text::count,
};

const RECENT: usize = 1000;

pub async fn run(env: &mut Env, command: Option<Clip>) -> Outcome {
    match command.unwrap_or(Clip::List(Limit { limit: 20 })) {
        Clip::List(limit) => list(env, limit.limit.into()).await,
        Clip::Copy { text, files } => copy(env, text, &files).await,
        Clip::Show { id } => show(env, &id).await,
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

async fn find(daemon: &mut Daemon, typed: &str) -> Result<Item, CliError> {
    let found = daemon
        .search(RECENT, |item| is_clip(item) && matches(typed, item.id))
        .await?;
    pick(typed, &found.items, "murmur clip").cloned()
}

async fn list(env: &mut Env, limit: usize) -> Outcome {
    let found = Daemon::connect(env).await?.search(limit, is_clip).await?;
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
                Event::ClipFiles(files) => count(files.len(), "file", "files"),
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
    if env.json {
        env.print_json(&clip)?;
        return Ok(exit::OK);
    }
    match &clip.event {
        // Another program gets the exact text. A terminal would act on it.
        Event::ClipText(text) if env.width.is_none() => env.write_raw(text.as_bytes())?,
        Event::ClipText(text) => {
            env.write_raw((crate::text::clean_lines(text) + "\n").as_bytes())?;
        }
        _ => {
            let names = Names::new(&daemon.status().await?, &[]);
            let block = messages::block(&env.look(), &names, &clip, true);
            env.print(&block)?;
        }
    }
    Ok(exit::OK)
}
