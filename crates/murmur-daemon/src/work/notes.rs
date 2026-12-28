//! The small files that Claude Code keeps beside the transcripts of subagents.

use std::{collections::HashMap, fs, io::Read, path::Path};

use murmur_proto::{WorkEntry, WorkKind};
use serde::Deserialize;

use super::open::{is_subagent_id, open_plain};

/// More of them are not looked at.
const MAX_NOTES: usize = 2000;
const MAX_NOTE: u64 = 64 * 1024;

/// Finds out which uses of a tool started a subagent. Beside the transcript of
/// each there is a note with the ID of that use.
pub(super) fn name_subagents(entries: &mut [WorkEntry], folder: &Path) {
    #[derive(Deserialize)]
    struct Note {
        #[serde(rename = "toolUseId")]
        call: String,
    }
    let is_open = |entry: &&mut WorkEntry| entry.kind == WorkKind::Tool && entry.call.is_some();
    let mut uses = HashMap::new();
    for entry in entries.iter_mut().filter(is_open) {
        if let Some(call) = entry.call.clone() {
            uses.insert(call, &mut entry.subagent);
        }
    }
    if uses.is_empty() {
        return;
    }
    let Ok(files) = fs::read_dir(folder) else {
        return;
    };
    for file in files.take(MAX_NOTES * 2).flatten() {
        let name = file.file_name();
        let id = name.to_str().and_then(|name| {
            let id = name.strip_prefix("agent-")?.strip_suffix(".meta.json")?;
            is_subagent_id(id).then(|| id.to_owned())
        });
        let Some(id) = id else { continue };
        let Ok(note) = open_plain(&file.path()) else {
            continue;
        };
        let mut json = Vec::new();
        if note.take(MAX_NOTE).read_to_end(&mut json).is_err() {
            continue;
        }
        if let Ok(note) = serde_json::from_slice::<Note>(&json)
            && let Some(subagent) = uses.remove(&note.call)
        {
            *subagent = Some(id);
            if uses.is_empty() {
                return;
            }
        }
    }
}
