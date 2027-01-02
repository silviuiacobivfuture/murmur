//! The MCP servers in the files of Claude Code, and the JSON of a new one.

use murmur_proto::{
    ClaudeRefused, ClaudeScope, KEY_MASK, LiveParts, MAX_LISTED, McpDraft, McpKind, McpServer,
    McpShown, McpState, hide_keys, tools_key,
};
use serde_json::{Map, Value, json};

use super::files::{Places, look};
use crate::drive::values;

/// One as it is in a file, with its keys. It never leaves this machine.
pub(super) struct Found {
    pub(super) name: String,
    pub(super) scope: ClaudeScope,
    pub(super) server: Value,
    state: McpState,
}

fn names(list: &Value, key: &str) -> Vec<String> {
    let all = list[key].as_array().into_iter().flatten();
    all.filter_map(|one| one.as_str().map(Into::into)).collect()
}

/// The nearest one wins if two have the same name, and it comes first.
pub(super) fn found(places: &Places, unread: &mut Vec<String>) -> Vec<Found> {
    let list = look(&places.list, unread);
    let keys = places.keys();
    let folders: Vec<&Value> = keys.iter().map(|key| &list["projects"][key]).collect();
    let mut settings = Vec::new();
    for scope in ClaudeScope::ALL {
        if let Some(file) = places.settings(scope) {
            settings.push(look(&file, unread));
        }
    }
    let mut off = Vec::new();
    let (mut yes, mut is_all_yes) = (Vec::new(), false);
    for one in folders.iter().copied().chain(&settings) {
        off.extend(names(one, "disabledMcpServers"));
        off.extend(names(one, "disabledMcpjsonServers"));
        yes.extend(names(one, "enabledMcpjsonServers"));
        is_all_yes |= one["enableAllProjectMcpServers"] == true;
    }
    let mut all = Vec::new();
    let mut add = |scope, servers: &Value| {
        for (name, server) in servers.as_object().into_iter().flatten() {
            let is_known = |one: &Found| one.name == *name && one.scope == scope;
            if all.iter().any(is_known) {
                continue;
            }
            let state = if off.contains(name) {
                McpState::Disabled
            } else if scope == ClaudeScope::Project && !is_all_yes && !yes.contains(name) {
                McpState::Unapproved
            } else {
                McpState::Unknown
            };
            all.push(Found {
                name: name.clone(),
                scope,
                server: server.clone(),
                state,
            });
        }
    };
    for folder in folders {
        add(ClaudeScope::Folder, &folder["mcpServers"]);
    }
    for file in places.of_project() {
        add(ClaudeScope::Project, &look(&file, unread)["mcpServers"]);
    }
    add(ClaudeScope::All, &list["mcpServers"]);
    all.truncate(MAX_LISTED);
    all
}

impl Found {
    /// What murmur can put together again after a change.
    fn is_plain(&self) -> bool {
        let Some(parts) = self.server.as_object() else {
            return false;
        };
        let known = match parts.get("type").and_then(Value::as_str) {
            Some("http" | "sse") => ["type", "url", "headers"],
            None | Some("stdio") if parts.contains_key("command") => ["command", "args", "env"],
            _ => return false,
        };
        let is_text = |all: &Value| match all {
            Value::Object(all) => all.values().all(Value::is_string),
            Value::Array(all) => all.iter().all(Value::is_string),
            one => one.is_string(),
        };
        parts
            .iter()
            .all(|(name, part)| is_text(part) && (name == "type" || known.contains(&&**name)))
    }

    pub(super) fn shown(&self) -> McpShown {
        let draft = self.server.as_object().map(McpDraft::from_json);
        match draft {
            Some(Ok(draft)) => McpShown {
                fixed: !self.is_plain(),
                ..draft.shown()
            },
            _ => McpShown {
                kind: self.server["type"].as_str().unwrap_or("unknown").into(),
                fixed: true,
                ..McpShown::default()
            },
        }
    }
}

/// An argument that the screen showed without its key is the one that is there.
fn restored(new: &[String], was: &[String]) -> Result<Vec<String>, ClaudeRefused> {
    let mut held: Vec<_> = hide_keys(was).into_iter().zip(was).collect();
    let one = |arg: &String| {
        if !arg.contains(KEY_MASK) {
            return Ok(arg.clone());
        }
        let at = held.iter().position(|(hidden, _)| hidden == arg);
        let gone = ClaudeRefused::Server("a part with a hidden key was changed. Type that key");
        at.map(|at| held.remove(at).1.clone()).ok_or(gone)
    };
    new.iter().map(one).collect()
}

/// What Claude Code saves. `was`: the one that is there.
pub(super) fn json(draft: &McpDraft, was: Option<&Found>) -> Result<Value, ClaudeRefused> {
    let was = was.map_or(&Value::Null, |was| &was.server);
    let text = |part: &Value| part.as_str().unwrap_or_default().to_owned();
    let mut server = Map::new();
    if draft.kind == McpKind::Stdio {
        let args = was["args"].as_array().into_iter().flatten();
        let args: Vec<_> = args.map(text).collect();
        server.insert("type".into(), "stdio".into());
        server.insert("command".into(), draft.command.trim().into());
        server.insert("args".into(), json!(restored(&draft.args, &args)?));
        let env = values::read_all(&draft.env, Some(&was["env"]))?;
        server.insert("env".into(), env.into());
    } else {
        let url = restored(std::slice::from_ref(&draft.url), &[text(&was["url"])])?;
        server.insert("type".into(), draft.kind.word().into());
        server.insert("url".into(), url.concat().into());
        let headers = values::read_all(&draft.headers, Some(&was["headers"]))?;
        if !headers.is_empty() {
            server.insert("headers".into(), headers.into());
        }
    }
    Ok(server.into())
}

/// All texts in it that can be a key, so that none of them gets into an error.
pub(super) fn keys_in(server: &Value) -> Vec<String> {
    match server {
        Value::String(text) => vec![text.clone()],
        Value::Array(all) => all.iter().flat_map(keys_in).collect(),
        Value::Object(all) => all.values().flat_map(keys_in).collect(),
        _ => Vec::new(),
    }
}

/// Together with what the Claude of the agent says about them now.
pub(super) fn with_live(found: Vec<Found>, live: Option<&LiveParts>) -> Vec<McpServer> {
    let mut all: Vec<_> = found
        .iter()
        .map(|one| McpServer {
            name: one.name.clone(),
            scope: one.scope,
            state: one.state,
            shown: Some(one.shown()),
            tools: Vec::new(),
        })
        .collect();
    for part in live.into_iter().flat_map(|live| &live.servers) {
        let state = serde_json::from_value(part.state.clone().into()).unwrap_or_default();
        let scope = ClaudeScope::from_flag(&part.scope);
        // The first one with this name is the one that counts.
        let at = all
            .iter()
            .position(|one| one.name == part.name && one.scope == scope)
            .or_else(|| all.iter().position(|one| one.name == part.name));
        let at = at.unwrap_or_else(|| {
            all.push(McpServer {
                name: part.name.clone(),
                scope,
                ..McpServer::default()
            });
            all.len() - 1
        });
        all[at].state = state;
        if let Some(tools) = live.and_then(|live| live.tools.get(&tools_key(&part.name))) {
            all[at].tools.clone_from(tools);
        }
    }
    all
}
