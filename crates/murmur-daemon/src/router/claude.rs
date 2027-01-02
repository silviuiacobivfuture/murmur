//! What the Claude of the router is started with. It has no tools but those of murmur for
//! it, so it can read no file and run no command, whatever a message says.

use std::{ffi::OsString, path::Path};

use murmur_proto::Tune;
use serde_json::json;

use crate::{DaemonError, contexts::prompt::Prompt, hub::Hub, profile::PROMPT};

/// What Claude Code shows as the name of the session.
pub(crate) const NAME: &str = "Router";
/// It only reads and chooses, and the Human waits for it.
const MODEL: &str = "sonnet";
const TEXT: &str = include_str!("router.md");
const SERVERS: &str = "router_mcp.json";
/// As Claude Code names them.
const TOOLS: &str = "mcp__murmur__places,mcp__murmur__hand_on";
/// Begins with `OWN_PROMPT`, as all of these.
pub(crate) const BEGIN: &str = "[murmur] The Human turned the router on, and murmur started this Claude session \
    for it. Read what murmur gave to you. If messages of the Human wait in it, do them now. \
    Otherwise say in one sentence that you are ready, and finish.";

/// What it uses, where the Human left something open.
pub(crate) fn tune(chosen: &Tune) -> Tune {
    chosen.or(&Tune {
        model: Some(MODEL.into()),
        effort: None,
    })
}

/// Writes its text and its only MCP server into files.
pub(crate) fn write(hub: &Hub, murmur: &Path) -> Result<Prompt, DaemonError> {
    let servers = json!({ "mcpServers": { "murmur": {
        "command": murmur.to_string_lossy(),
        "args": ["mcp", "--router"],
    } } });
    hub.profile.save_text(PROMPT, TEXT)?;
    hub.profile.save(SERVERS, &servers)?;
    Ok(Prompt {
        file: Some(hub.profile.path(PROMPT)),
        marks: String::new(),
        router: Some(hub.profile.path(SERVERS)),
    })
}

/// Beside those that every Claude gets which murmur starts.
pub(crate) fn options(servers: &Path) -> Vec<OsString> {
    let mut all: Vec<OsString> = ["--name", NAME, "--tools", ""].map(OsString::from).into();
    all.extend(["--strict-mcp-config", "--mcp-config"].map(OsString::from));
    all.push(servers.into());
    all.extend(["--allowedTools", TOOLS].map(OsString::from));
    all
}
