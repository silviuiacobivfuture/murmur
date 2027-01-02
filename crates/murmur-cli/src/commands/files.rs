//! `murmur files` and `murmur transfers`.

use std::path::{Path, PathBuf};

use murmur_proto::{Attachment, Direction, Item, Moving, Reply, Request, Status, Transfer};

use super::{Outcome, messages::file_name, success};
use crate::{
    CliError, Env,
    args::{Files, Limit},
    daemon::Daemon,
    error::exit,
    ids::{attachments, is_prefix, short_hash},
    look::{Look, Tone},
    table::{Cell, cell, column, table},
    text::{bytes, clean},
};

const RECENT: usize = 1000;

pub async fn run(env: &mut Env, command: Option<Files>) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    match command.unwrap_or(Files::List(Limit { limit: 20 })) {
        Files::List(limit) => {
            // A text that was copied with files is no file.
            let has_files =
                |item: &Item| attachments(&item.event).iter().any(|file| !file.is_text());
            let found = daemon.search(limit.limit.into(), has_files).await?;
            list(env, &found.items, limit.limit.into())
        }
        Files::Save { ids, folder } => {
            let folder = self::folder(env, &folder.to)?;
            let mut hashes = Vec::new();
            for id in &ids {
                hashes.push(find(&mut daemon, id).await?);
            }
            save(env, &mut daemon, &hashes, &folder).await
        }
    }
}

fn list(env: &mut Env, items: &[Item], limit: usize) -> Outcome {
    let files: Vec<(&Item, &Attachment)> = items
        .iter()
        .flat_map(|item| {
            attachments(&item.event)
                .iter()
                .filter(|file| !file.is_text())
                .map(move |file| (item, file))
        })
        .take(limit)
        .collect();
    if env.json {
        let files: Vec<_> = files
            .iter()
            .map(|(item, file)| {
                serde_json::json!({
                    "file": file, "machine": item.machine, "timestamp": item.timestamp,
                    "entry": item.id,
                })
            })
            .collect();
        env.print_json(&serde_json::json!({ "files": files }))?;
        return Ok(exit::OK);
    }
    let look = env.look();
    let rows: Vec<_> = files
        .iter()
        .map(|(item, file)| {
            vec![
                cell(Tone::Strong, short_hash(&file.hash)),
                file_name(file).into(),
                bytes(file.size).into(),
                item.machine.as_str().into(),
                cell(Tone::Quiet, look.time(item.timestamp.millis)),
            ]
        })
        .collect();
    let columns = [
        column("ID"),
        column("NAME").flexible(),
        column("SIZE").optional(1),
        column("FROM").optional(2),
        column("TIME").optional(3),
    ];
    let text = if rows.is_empty() {
        "No files yet. Attach one with `murmur send <agent@machine> --file <path>`.".into()
    } else {
        table(&look, &columns, &rows)
            + &look.hint("Save one with `murmur files save <id> --to <folder>`.")
    };
    env.print(&text)?;
    Ok(exit::OK)
}

async fn find(daemon: &mut Daemon, typed: &str) -> Result<[u8; 32], CliError> {
    let named = |file: &&Attachment| is_prefix(typed, &file.hash);
    let found = daemon
        .search(RECENT, |item| {
            attachments(&item.event).iter().any(|f| named(&f))
        })
        .await?;
    let mut hashes = found
        .items
        .iter()
        .flat_map(|item| attachments(&item.event))
        .filter(named)
        .map(|file| file.hash);
    // The same file can appear in many entries.
    match hashes.next() {
        Some(first) if hashes.all(|hash| hash == first) => Ok(first),
        Some(_) => Err(CliError::AmbiguousItem(typed.into())),
        None => Err(CliError::UnknownItem {
            id: typed.into(),
            list: "murmur files",
        }),
    }
}

/// The folder to save into, which must exist.
pub fn folder(env: &Env, path: &Path) -> Result<PathBuf, CliError> {
    let problem = |detail: String| CliError::File {
        path: path.to_owned(),
        detail,
    };
    // Resolved fully, so the path shown afterwards has no "./" in it.
    let full = std::fs::canonicalize(env.absolute(path)).map_err(|e| problem(e.to_string()))?;
    if !full.is_dir() {
        return Err(problem("it is not a folder".into()));
    }
    if full.to_str().is_none() {
        return Err(problem("its name is not valid UTF-8 text".into()));
    }
    Ok(full)
}

pub async fn save(
    env: &mut Env,
    daemon: &mut Daemon,
    hashes: &[[u8; 32]],
    folder: &Path,
) -> Outcome {
    let mut paths = Vec::new();
    for hash in hashes {
        let request = Request::SaveFile {
            hash: *hash,
            folder: folder.to_owned(),
            packed: false,
        };
        let Reply::Saved { path } = daemon.request(env, &request).await? else {
            return Err(CliError::UnexpectedReply);
        };
        if !env.json {
            let line = success(env, &format!("Saved {}", clean(&path.to_string_lossy())));
            env.print(&line)?;
        }
        paths.push(path);
    }
    if env.json {
        env.print_json(&serde_json::json!({ "saved": paths }))?;
    }
    Ok(exit::OK)
}

pub async fn transfers(env: &mut Env) -> Outcome {
    let transfers = Daemon::connect(env).await?.status().await?.transfers;
    if env.json {
        env.print_json(&serde_json::json!({ "transfers": transfers }))?;
        return Ok(exit::OK);
    }
    let text = if transfers.is_empty() {
        "Nothing is being transferred.".into()
    } else {
        transfer_view(&env.look(), &transfers)
    };
    env.print(&text)?;
    Ok(exit::OK)
}

pub fn transfer_name(transfer: &Transfer) -> String {
    let name = clean(&transfer.name);
    match transfer.what {
        _ if !name.trim().is_empty() => name,
        Moving::Message => "message".into(),
        Moving::Clip => "clip".into(),
        Moving::File => "file".into(),
    }
}

/// Zero for an empty total, so that nothing is divided by zero.
pub fn percent(transfer: &Transfer) -> u64 {
    let (done, total) = (u128::from(transfer.done), u128::from(transfer.total));
    let percent = (done * 100).checked_div(total).unwrap_or(0).min(100);
    u64::try_from(percent).unwrap_or(100)
}

fn progress(transfer: &Transfer) -> Cell {
    if transfer.failed {
        return cell(Tone::Bad, "✗ failed");
    }
    if transfer.done >= transfer.total {
        return cell(Tone::Good, "✓ complete");
    }
    let percent = percent(transfer);
    let filled = usize::try_from(percent / 10).unwrap_or(0);
    let bar = "█".repeat(filled) + &"░".repeat(10 - filled);
    cell(Tone::Warn, format!("{bar} {percent}%"))
}

/// What moves now, or did not arrive. `None` if there is nothing of that.
pub fn moving(look: &Look, status: &Status) -> Option<String> {
    let moving: Vec<_> = status
        .transfers
        .iter()
        .filter(|transfer| transfer.done < transfer.total || transfer.failed)
        .cloned()
        .collect();
    (!moving.is_empty()).then(|| transfer_view(look, &moving))
}

pub fn transfer_view(look: &Look, transfers: &[Transfer]) -> String {
    let rows: Vec<_> = transfers
        .iter()
        .map(|transfer| {
            let direction = match transfer.direction {
                Direction::Sending => "↑ to",
                Direction::Receiving => "↓ from",
            };
            vec![
                cell(Tone::Strong, format!("{direction} {}", transfer.machine)),
                transfer_name(transfer).into(),
                progress(transfer),
                bytes(transfer.total).into(),
            ]
        })
        .collect();
    let columns = [
        column("TRANSFER"),
        column("NAME").flexible().optional(2),
        column("PROGRESS"),
        column("SIZE").optional(1),
    ];
    table(look, &columns, &rows)
}
