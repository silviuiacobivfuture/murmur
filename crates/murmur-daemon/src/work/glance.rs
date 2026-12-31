//! What the running subagents do, in a few words for the status. Everybody on this
//! machine can read that, so it says which tool, but nothing of commands, addresses
//! or contents.

use std::{
    collections::HashMap,
    io::Read,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use murmur_proto::{AgentStatus, Subagent, WorkKind};
use serde::Deserialize;
use tokio::{task::block_in_place, time::sleep};

use super::{
    lines::{Backwards, Source, Step},
    open::{Found, is_subagent_id, open, open_plain},
    parse::record,
    paths,
};
use crate::{
    DaemonError,
    house::House,
    hub::{Hub, now},
    presence,
};

const LOOK: Duration = Duration::from_secs(3);
/// Lines that are read back from the end until there is a tool.
const LINES: usize = 12;
const MAX_NOTE: u64 = 64 * 1024;
/// Those of a Claude that ended while the daemon did not run are closed after this.
const SILENT: Duration = Duration::from_secs(60);

/// What earlier looks found.
#[derive(Default)]
struct Seen {
    /// How long each transcript was, by the ID of its subagent.
    sizes: HashMap<String, u64>,
    /// Since when agents that are closed have running subagents.
    closed: HashMap<String, Instant>,
}

/// Follows the subagents of all agents here.
pub(crate) async fn follow(house: Arc<House>) {
    let mut seen = Seen::default();
    loop {
        sleep(LOOK).await;
        let mut running = Vec::new();
        for room in house.rooms() {
            let hub = &room.hub;
            if !hub.is_in_room() || hub.is_removed() {
                continue;
            }
            match block_in_place(|| look(hub, &mut seen)) {
                Ok(ids) => running.extend(ids),
                Err(error) => hub.problem(&error),
            }
        }
        seen.sizes.retain(|id, _| running.contains(id));
        seen.closed.retain(|session, _| running.contains(session));
    }
}

/// Returns the sessions with running subagents, and the IDs of these.
fn look(hub: &Hub, seen: &mut Seen) -> Result<Vec<String>, DaemonError> {
    let all = hub.with(|active| {
        let engine = &active.engine;
        let running = engine.running_subagents();
        // Without any, this costs nothing.
        let mut paths = match running.is_empty() {
            true => super::Paths::default(),
            false => paths(engine)?,
        };
        let all = running.into_iter().map(|(session, subagents)| {
            let is_closed = engine
                .agent_state(&session)
                .is_ok_and(|(status, _)| status == AgentStatus::Offline);
            let path = paths.remove(&session).map(PathBuf::from);
            (session, subagents, path, is_closed)
        });
        Ok::<_, DaemonError>(all.collect::<Vec<_>>())
    })?;
    let mut running = Vec::new();
    let mut is_new = false;
    for (session, subagents, path, is_closed) in all {
        running.push(session.clone());
        running.extend(subagents.iter().map(|one| one.id.clone()));
        if is_closed {
            let since = seen
                .closed
                .entry(session.clone())
                .or_insert_with(Instant::now);
            if since.elapsed() > SILENT && !presence::is_there(hub, &session) {
                hub.update(|engine| engine.agent_offline(&session, now()))?;
            }
            continue;
        }
        seen.closed.remove(&session);
        let Some(path) = path else { continue };
        for one in subagents {
            let Some(found) = open(&path, &session, Some(&one.id)) else {
                continue;
            };
            let (task, doing) = glance(found, &one, &mut seen.sizes);
            if task.is_empty() && doing.is_empty() {
                continue;
            }
            is_new |= hub.with(|active| {
                let engine = &mut active.engine;
                engine.describe_subagent(&session, &one.id, &task, &doing)
            })?;
        }
    }
    if is_new {
        hub.changed();
    }
    Ok(running)
}

/// Its task, and what it does. Either is empty if there is nothing new about it.
fn glance(found: Found, one: &Subagent, sizes: &mut HashMap<String, u64>) -> (String, String) {
    let task = match one.task.is_empty() {
        true => task(&found, &one.id).unwrap_or_default(),
        false => String::new(),
    };
    let size = found.file.metadata().map_or(0, |file| file.len());
    if sizes.insert(one.id.clone(), size) == Some(size) {
        return (task, String::new());
    }
    (task, doing(found).unwrap_or_default())
}

/// What the agent called the task, from the note beside the transcript.
fn task(found: &Found, id: &str) -> Option<String> {
    #[derive(Deserialize)]
    struct Note {
        description: String,
    }
    if !is_subagent_id(id) {
        return None;
    }
    let note = open_plain(&found.subagents.join(format!("agent-{id}.meta.json"))).ok()?;
    let mut json = Vec::new();
    note.take(MAX_NOTE).read_to_end(&mut json).ok()?;
    serde_json::from_slice::<Note>(&json)
        .ok()
        .map(|note| note.description)
}

/// The tool that was used last, and for some tools what for.
fn doing(found: Found) -> Option<String> {
    let mut source = Source::new(found.file).ok()?;
    let mut lines = Backwards::newest(&source);
    lines.settle(&mut source).ok()?;
    for _ in 0..LINES {
        let Step::Line { bytes, .. } = lines.next(&mut source).ok()? else {
            return None;
        };
        let pieces = record(&bytes, true).pieces;
        let tool = pieces
            .iter()
            .rev()
            .find(|piece| piece.kind == WorkKind::Tool);
        if let Some(tool) = tool {
            return Some(match purpose(&tool.text) {
                Some(purpose) => format!("{}: {purpose}", tool.name),
                None => tool.name.clone(),
            });
        }
    }
    None
}

/// From what a tool was given, see `input`: a description, or the name of a file.
fn purpose(given: &str) -> Option<String> {
    let field = |name: &str| {
        let mut lines = given.lines();
        let found = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(": "));
        found.map(str::trim).filter(|text| !text.is_empty())
    };
    let file = || field("file_path").and_then(|path| path.rsplit(['/', '\\']).next());
    field("description").or_else(file).map(Into::into)
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use super::*;

    fn found(folder: &Path, lines: &[&str]) -> Found {
        let project = folder.canonicalize().unwrap().join("projects/app");
        let subagents = project.join("s1/subagents");
        fs::create_dir_all(&subagents).unwrap();
        let path = project.join("s1.jsonl");
        fs::write(&path, "x").unwrap();
        fs::write(subagents.join("agent-a1.jsonl"), lines.join("\n") + "\n").unwrap();
        let note = r#"{"agentType":"Explore","description":"Find the login code"}"#;
        fs::write(subagents.join("agent-a1.meta.json"), note).unwrap();
        open(&path, "s1", Some("a1")).unwrap()
    }

    #[test]
    fn it_says_the_task_and_the_last_tool_once() {
        let folder = tempfile::tempdir().unwrap();
        let one = |task: &str| Subagent {
            id: "a1".into(),
            task: task.into(),
            ..Subagent::default()
        };
        let using = |name: &str, input: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"t","name":"{name}","input":{input}}}]}}}}"#
            )
        };
        let read = using("Read", r#"{"file_path":"/home/ann/secret/a.rs"}"#);
        let bash = using("Bash", r#"{"command":"curl -u ann:pw x"}"#);
        let result = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t","content":"ok"}]}}"#;
        let mut sizes = HashMap::new();
        let seen = glance(
            found(folder.path(), &[&bash, &read, result]),
            &one(""),
            &mut sizes,
        );
        assert_eq!(seen, ("Find the login code".into(), "Read: a.rs".into()));
        let same = found(folder.path(), &[&bash, &read, result]);
        assert_eq!(glance(same, &one("t"), &mut sizes), Default::default());
        // A command can hold anything.
        let longer = found(folder.path(), &[&bash, &read, result, &bash]);
        let seen = glance(longer, &one("t"), &mut sizes);
        assert_eq!(seen, (String::new(), "Bash".into()));
        let told = using(
            "Bash",
            r#"{"command":"x\ny","description":"Run the tests"}"#,
        );
        let seen = doing(found(folder.path(), &[&told]));
        assert_eq!(seen.unwrap(), "Bash: Run the tests");
    }
}
