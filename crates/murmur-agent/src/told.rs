//! What an agent was told last about its room, its work and its tasks. So it
//! hears of a change on its next turn, and of nothing twice.
//!
//! Kept beside the note of its Claude process, only as numbers that tell one
//! text from another. Where there is no such place, an agent is told at its
//! start only, and the tools `room` and `tasks` show how things are.

use std::{
    collections::BTreeMap,
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
};

use murmur_client::instances::folder;
use murmur_core::Address;
use murmur_proto::Status;
use serde::{Deserialize, Serialize};

use crate::{
    Context,
    room_text::{self, Part},
};

#[derive(Default, Serialize, Deserialize)]
struct Told {
    claude_session: String,
    parts: BTreeMap<String, u64>,
}

fn path(context: &Context) -> Option<PathBuf> {
    let folder = folder(&context.socket)?;
    Some(folder.join(format!("{}.told", context.claude_pid?)))
}

fn number(text: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Everything, for a Claude that starts or whose conversation was made shorter.
pub(crate) fn all(context: &Context, session: &str, status: &Status, me: &Address) -> String {
    let parts = room_text::parts(status, me);
    remember(context, session, &parts);
    join(parts.iter().filter(|part| !part.is_known))
}

/// What is different since this agent was told last. Empty if nothing is.
pub(crate) fn news(context: &Context, session: &str, status: &Status, me: &Address) -> String {
    // The router has no room, no roles and no tasks.
    let Some(path) = path(context).filter(|_| !status.router.is_group) else {
        return String::new();
    };
    let told = fs::read(path).ok();
    let told = told.and_then(|bytes| serde_json::from_slice::<Told>(&bytes).ok());
    let Some(told) = told.filter(|told| told.claude_session == session) else {
        // Just enabled, or started by murmur to lead.
        return all(context, session, status, me);
    };
    let parts = room_text::parts(status, me);
    let changed = |part: &&Part| told.parts.get(part.key) != Some(&number(&part.text));
    let changed: Vec<_> = parts.iter().filter(changed).collect();
    let gone = told
        .parts
        .keys()
        .filter(|key| parts.iter().all(|part| part.key != **key));
    let gone: Vec<_> = gone.filter_map(|key| room_text::gone(key)).collect();
    if changed.is_empty() && gone.is_empty() {
        return String::new();
    }
    remember(context, session, &parts);
    let mut out = String::from("This changed in murmur since you were told last:\n");
    out += &join(changed.into_iter());
    for line in gone {
        out += line;
        out.push('\n');
    }
    out
}

fn join<'a>(parts: impl Iterator<Item = &'a Part>) -> String {
    let mut out = String::new();
    for part in parts {
        out += part.text.trim_end();
        out.push('\n');
    }
    out
}

/// If this fails, the agent is told once more, which does no harm.
fn remember(context: &Context, session: &str, parts: &[Part]) {
    let Some(path) = path(context) else { return };
    let numbers = parts
        .iter()
        .map(|part| (part.key.to_owned(), number(&part.text)));
    let told = Told {
        claude_session: session.into(),
        parts: numbers.collect(),
    };
    if let Ok(json) = serde_json::to_vec(&told) {
        write(&path, &json);
    }
}

pub(crate) fn write(path: &Path, json: &[u8]) {
    let Some(folder) = path.parent() else { return };
    let _ = fs::create_dir_all(folder);
    // Two hooks can write at once, so each has a draft of its own.
    let draft = path.with_extension(format!("{}.draft", std::process::id()));
    if fs::write(&draft, json).is_ok() {
        let _ = fs::rename(&draft, path);
    }
}

pub(crate) fn forget(context: &Context) {
    if let Some(path) = path(context) {
        let _ = fs::remove_file(path);
    }
}
