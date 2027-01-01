//! Gives a closed conversation the name of its agent. A running Claude gets it from a
//! hook, but nothing runs for a closed one, and the Human wants to resume it by name.

use std::{
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::Arc,
    time::Duration,
};

use murmur_core::Label;
use murmur_engine::EngineError;
use serde_json::json;
use tokio::{task::block_in_place, time::sleep};

use super::{open::open_to_add, paths};
use crate::hub::{Hub, now};

/// A Claude that ends still writes, also its former title.
const SETTLED_MILLIS: u64 = 5_000;

/// Names all that wait for it in a room.
pub(crate) fn name_closed(hub: &Arc<Hub>) {
    // Before this machine is in a room there is nobody to name.
    if hub.room_id().is_none() {
        return;
    }
    let found = hub.with(|active| {
        let engine = &mut active.engine;
        let mut due = Vec::new();
        let mut later = None;
        for (session, since) in engine.closed_untitled() {
            let left = since.saturating_add(SETTLED_MILLIS).saturating_sub(now());
            if left > 0 {
                later = Some(left.min(SETTLED_MILLIS));
                continue;
            }
            // One try for each name. A hook gives it too when the conversation goes on.
            let name = engine.give_title(&session, now())?;
            let path = paths(engine)?.remove(&session);
            due.extend(name.zip(path).map(|(name, path)| (session, name, path)));
        }
        Ok::<_, EngineError>((due, later))
    });
    let (due, later) = match found {
        Ok(found) => found,
        Err(error) => return hub.problem(&error),
    };
    for (session, name, path) in due {
        // Claude Code may have deleted it. Then there is nothing to name.
        let _ = block_in_place(|| add_title(Path::new(&path), &session, &name));
    }
    if let Some(millis) = later {
        let waiting = hub.clone();
        hub.spawn(async move {
            sleep(Duration::from_millis(millis)).await;
            waiting.changed();
        });
    }
}

/// Writes what Claude Code itself writes for `/rename`.
fn add_title(path: &Path, session: &str, name: &Label) -> io::Result<()> {
    let mut file = open_to_add(path, session)?;
    let mut last = [0];
    file.seek(SeekFrom::End(-1))?;
    file.read_exact(&mut last)?;
    let line = json!({
        "type": "custom-title",
        "customTitle": name.as_str(),
        "sessionId": session,
    });
    // In one piece, and never into a line that is not complete.
    let start = if last == *b"\n" { "" } else { "\n" };
    file.write_all(format!("{start}{line}\n").as_bytes())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    const SESSION: &str = "0b5f2a52-8f0e-4b3c-9c8e-1f2a3b4c5d6e";

    #[test]
    fn a_title_goes_to_the_end_on_a_line_of_its_own() {
        let home = tempfile::tempdir().unwrap();
        let home = fs::canonicalize(home.path()).unwrap();
        let folder = home.join(".claude/projects/-work");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join(format!("{SESSION}.jsonl"));
        let name = "api".parse().unwrap();
        assert!(add_title(&path, SESSION, &name).is_err(), "never makes one");
        for before in ["{}\n", "{}"] {
            fs::write(&path, before).unwrap();
            add_title(&path, SESSION, &name).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            let lines: Vec<_> = text.lines().collect();
            assert_eq!(lines.len(), 2, "{text}");
            let title: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
            assert_eq!(title["customTitle"], "api");
            assert_eq!(title["sessionId"], SESSION);
        }
        assert!(add_title(&path, "another", &name).is_err());
    }
}
