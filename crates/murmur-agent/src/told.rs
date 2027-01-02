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
    Context, clock,
    room_text::{self, Part},
    text::now,
};

#[derive(Default, Serialize, Deserialize)]
struct Told {
    claude_session: String,
    parts: BTreeMap<String, u64>,
    /// When it heard last how its tasks stand in time, and what was to say about that.
    #[serde(default)]
    clock: Option<(u64, u64)>,
}

/// How long an agent goes on without hearing the time, if nothing about it is new. Each line
/// costs tokens on every turn after it.
const CLOCK_EVERY: u64 = 30 * 60 * 1000;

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
    remember(context, session, &parts, None);
    join(parts.iter().filter(|part| !part.is_known)) + &time(context, session, status, me)
}

fn told(context: &Context, session: &str) -> Option<Told> {
    let told = fs::read(path(context)?).ok()?;
    let told = serde_json::from_slice::<Told>(&told).ok();
    told.filter(|told| told.claude_session == session)
}

/// The time now and how the tasks of the agent stand in it: if something about that is new,
/// and else once in a while.
pub(crate) fn time(context: &Context, session: &str, status: &Status, me: &Address) -> String {
    let now = now();
    let said = clock::of_turn(status, me, now);
    let Some(mut told) = told(context, session).filter(|_| !said.is_empty()) else {
        return String::new();
    };
    let signs = number(&clock::signs(status, me, now));
    if knows_time(told.clock, signs, now) {
        return String::new();
    }
    told.clock = Some((now, signs));
    save(context, &told);
    said
}

/// Whether it heard the same a short time ago. A clock that was set back counts as new.
fn knows_time(heard: Option<(u64, u64)>, signs: u64, now: u64) -> bool {
    let is_near = |at: u64| (at..at.saturating_add(CLOCK_EVERY)).contains(&now);
    heard.is_some_and(|(at, before)| before == signs && is_near(at))
}

/// What is different since this agent was told last. Empty if nothing is.
pub(crate) fn news(context: &Context, session: &str, status: &Status, me: &Address) -> String {
    // The router has no room, no roles and no tasks.
    if path(context).is_none() || status.router.is_group {
        return String::new();
    }
    let Some(told) = told(context, session) else {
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
    remember(context, session, &parts, told.clock);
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
fn remember(context: &Context, session: &str, parts: &[Part], clock: Option<(u64, u64)>) {
    let numbers = parts
        .iter()
        .map(|part| (part.key.to_owned(), number(&part.text)));
    let told = Told {
        claude_session: session.into(),
        parts: numbers.collect(),
        clock,
    };
    save(context, &told);
}

fn save(context: &Context, told: &Told) {
    if let (Some(path), Ok(json)) = (path(context), serde_json::to_vec(told)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_is_said_again_after_a_while_or_if_something_is_new() {
        let heard = Some((1_000, 7));
        assert!(!knows_time(None, 7, 1_000));
        assert!(knows_time(heard, 7, 1_000 + CLOCK_EVERY - 1));
        assert!(!knows_time(heard, 7, 1_000 + CLOCK_EVERY));
        assert!(!knows_time(heard, 8, 1_001));
        assert!(!knows_time(heard, 7, 999));
    }
}
