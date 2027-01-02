//! `murmur agents mcp`: what `/mcp` and `claude mcp` are in Claude Code.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{
    ClaudeChange, ClaudeParts, DriveAsk, DriveReply, LOGIN_NOTE, McpDraft, McpKind, McpServer,
    McpState, McpValue, Reply, Secret, login_command,
};

use super::{Outcome, drive, finish, password};
use crate::{
    CliError, Env,
    args::{Mcp, McpAct, PlaceWord, ServerParts},
    daemon::{Daemon, PASSWORD},
    error::exit,
    look::{Look, Tone},
    table::{cell, column, table},
    text::{clean, clean_lines},
};

pub async fn run(env: &mut Env, daemon: &mut Daemon, args: Mcp) -> Outcome {
    drive::by_hand(env)?;
    let agent: Address = args.agent.parse()?;
    let Some(act) = args.act else {
        return show(env, daemon, &agent).await;
    };
    let (change, yes) = match act {
        McpAct::Add {
            name,
            place,
            parts,
            yes,
        } => {
            let scope = place.map(PlaceWord::scope).unwrap_or_default();
            let server = Box::new(draft(env, McpDraft::default(), parts)?);
            let replaces = false;
            let change = ClaudeChange::PutServer {
                name,
                scope,
                server,
                replaces,
            };
            (change, yes)
        }
        McpAct::Paste { name, place, yes } => (pasted(env, daemon, name, place).await?, yes),
        McpAct::Edit {
            name,
            place,
            parts,
            without,
            yes,
        } => {
            let found = look(env, daemon, &agent).await?;
            let one = named(&found, &name, place)?;
            let mut before = kept(one).ok_or_else(|| CliError::Usage {
                message: format!("murmur cannot change {}", clean(&name)),
                fix: "change it where it comes from, or in the files of Claude Code".into(),
            })?;
            for name in &without {
                let is_there = before.env.remove(name).is_some();
                if before.headers.remove(name).is_none() && !is_there {
                    return Err(unknown(name));
                }
            }
            let scope = one.scope;
            let server = Box::new(draft(env, before, parts)?);
            let replaces = true;
            let change = ClaudeChange::PutServer {
                name,
                scope,
                server,
                replaces,
            };
            (change, yes)
        }
        McpAct::Remove { name, place, yes } => {
            let found = look(env, daemon, &agent).await?;
            let scope = named(&found, &name, place)?.scope;
            (ClaudeChange::RemoveServer { name, scope }, yes)
        }
        McpAct::On { name } => (ClaudeChange::TurnServer { name, on: true }, true),
        McpAct::Off { name } => (ClaudeChange::TurnServer { name, on: false }, true),
        McpAct::Connect { name } => (ClaudeChange::ReconnectServer { name }, true),
        McpAct::Login { name } => {
            let found = look(env, daemon, &agent).await?;
            named(&found, &name, None)?;
            return login(env, &agent, &found.folder, &name);
        }
    };
    self::change(env, daemon, &agent, change, yes).await
}

/// One question with what happens, and the password if it needs that.
pub(super) async fn change(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &Address,
    change: ClaudeChange,
    yes: bool,
) -> Outcome {
    let ask = |sure, password| DriveAsk::Change {
        agent: agent.clone(),
        change: Box::new(change.clone()),
        sure,
        password,
    };
    // Its own machine does not know of a question for what its Claude does at once.
    let password = if change.is_live() {
        None
    } else {
        let asked = drive::ask(env, daemon, ask(false, None)).await?;
        let DriveReply::Asks { lines, password } = asked else {
            return Err(CliError::UnexpectedReply);
        };
        env.note(&clean_lines(&lines.join("\n")));
        if !yes {
            env.confirm(&format!("Do this on {}?", agent.machine), false)?;
        }
        match password {
            true => Some(password::typed(env, PASSWORD)?),
            false => None,
        }
    };
    let reply = drive::ask(env, daemon, ask(true, password)).await?;
    match &reply {
        DriveReply::Began { id } => drive::wait(env, daemon, agent, id).await,
        DriveReply::Changed { text, restart } => {
            let mut done = clean(text);
            if *restart {
                done += &format!(
                    " It counts from the next start of the agent: `murmur agents restart {agent}`."
                );
            }
            finish(env, &Reply::Drive(reply.clone()), &done)
        }
        _ => Err(CliError::UnexpectedReply),
    }
}

pub(super) async fn look(
    env: &mut Env,
    daemon: &mut Daemon,
    agent: &Address,
) -> Result<ClaudeParts, CliError> {
    let agent = agent.clone();
    match drive::ask(env, daemon, DriveAsk::Parts { agent }).await? {
        DriveReply::Parts(parts) => Ok(*parts),
        _ => Err(CliError::UnexpectedReply),
    }
}

fn unknown(name: &str) -> CliError {
    CliError::Usage {
        message: format!("there is no {} here", clean(name)),
        fix: "`murmur agents mcp AGENT@MACHINE` shows the names".into(),
    }
}

/// One with this name in a file that the Human can change, or any other one.
fn named<'a>(
    found: &'a ClaudeParts,
    name: &str,
    place: Option<PlaceWord>,
) -> Result<&'a McpServer, CliError> {
    let fits =
        |one: &&McpServer| one.name == name && place.is_none_or(|place| place.scope() == one.scope);
    let mut all = found.servers.iter().filter(fits);
    match (all.next(), all.next()) {
        (Some(one), None) => Ok(one),
        (None, _) => Err(unknown(name)),
        (Some(_), Some(_)) => Err(CliError::Usage {
            message: format!("there is more than one server {}", clean(name)),
            fix: "add --for folder, --for project or --for all".into(),
        }),
    }
}

/// What is there, to change only a part of it. Each value stays, and nobody sees it.
fn kept(one: &McpServer) -> Option<McpDraft> {
    let shown = one.shown.as_ref().filter(|shown| !shown.fixed)?;
    let all = |names: &[String]| -> BTreeMap<String, McpValue> {
        let names = names.iter().cloned();
        names.map(|name| (name, McpValue::Kept)).collect()
    };
    Some(McpDraft {
        kind: McpKind::from_word(&shown.kind)?,
        command: shown.command.clone(),
        args: shown.args.clone(),
        url: shown.url.clone(),
        env: all(&shown.env),
        headers: all(&shown.headers),
    })
}

/// Puts what was typed over what there was.
fn draft(env: &mut Env, mut draft: McpDraft, typed: ServerParts) -> Result<McpDraft, CliError> {
    if let Some(url) = typed.url {
        draft.kind = match typed.sse {
            true => McpKind::Sse,
            false => McpKind::Http,
        };
        draft.url = url;
        draft.command.clear();
        draft.args.clear();
        draft.env.clear();
    }
    let mut words = typed.command.into_iter();
    if let Some(command) = words.next() {
        draft.kind = McpKind::Stdio;
        draft.command = command;
        draft.args = words.collect();
        draft.url.clear();
        draft.headers.clear();
    }
    for text in typed.env {
        let (name, value) = value(env, &text, "--env NAME=VALUE")?;
        draft.env.insert(name, value);
    }
    for text in typed.header {
        let (name, value) = value(env, &text, "--header NAME=VALUE")?;
        draft.headers.insert(name, value);
    }
    Ok(draft)
}

fn value(env: &mut Env, text: &str, flag: &'static str) -> Result<(String, McpValue), CliError> {
    if let Some((name, value)) = text.split_once('=') {
        return Ok((name.to_owned(), McpValue::typed(value)));
    }
    let typed = env.pin(&format!("Value of {}, it is not shown: ", clean(text)))?;
    let typed = typed.ok_or(CliError::NeedsInput {
        what: "a value",
        flag,
    })?;
    Ok((text.to_owned(), McpValue::typed(&typed.0)))
}

async fn pasted(
    env: &mut Env,
    daemon: &mut Daemon,
    name: Option<String>,
    place: Option<PlaceWord>,
) -> Result<ClaudeChange, CliError> {
    let text = Secret(env.read_text()?);
    let read = drive::ask(env, daemon, DriveAsk::ReadServer { text }).await?;
    let DriveReply::Server {
        name: found,
        scope,
        server,
    } = read
    else {
        return Err(CliError::UnexpectedReply);
    };
    let name = name.unwrap_or(found);
    if name.is_empty() {
        return Err(CliError::NeedsInput {
            what: "the name of the server",
            flag: "--name",
        });
    }
    Ok(ClaudeChange::PutServer {
        name,
        scope: place.map(PlaceWord::scope).or(scope).unwrap_or_default(),
        server,
        replaces: false,
    })
}

fn login(env: &mut Env, agent: &Address, folder: &str, name: &str) -> Outcome {
    let command = login_command(folder, name);
    if env.json {
        env.print_json(&serde_json::json!({ "machine": agent.machine, "command": command }))?;
        return Ok(exit::OK);
    }
    let command = command.unwrap_or_else(|| "claude mcp".into());
    env.note(LOGIN_NOTE);
    env.print(&format!("{command}\n"))?;
    Ok(exit::OK)
}

pub(super) async fn show(env: &mut Env, daemon: &mut Daemon, agent: &Address) -> Outcome {
    let found = look(env, daemon, agent).await?;
    if env.json {
        env.print_json(&found)?;
        return Ok(exit::OK);
    }
    for file in &found.unread {
        env.note(&format!("murmur cannot read {}.", clean(file)));
    }
    let look = env.look();
    let mut text = list(&look, &found.servers);
    if !found.is_live {
        text += &look.hint("The agent does not say how they stand. This is what its files say.");
    }
    let agent = agent.to_string();
    text += &look.hint(&format!(
        "`murmur agents mcp {agent} add --help` shows how to add one."
    ));
    env.print(&text)?;
    Ok(exit::OK)
}

fn tone(state: McpState) -> Tone {
    match state {
        McpState::Connected => Tone::Good,
        McpState::Failed => Tone::Bad,
        McpState::NeedsAuth | McpState::Unapproved => Tone::Warn,
        McpState::Pending | McpState::Disabled | McpState::Unknown => Tone::Quiet,
    }
}

fn list(look: &Look, all: &[McpServer]) -> String {
    if all.is_empty() {
        return "This agent has no MCP servers.\n".into();
    }
    let row = |one: &McpServer| {
        let tools = match one.tools.len() {
            0 => String::new(),
            count => count.to_string(),
        };
        let how = one.shown.as_ref().map(|shown| clean(&shown.line()));
        vec![
            cell(Tone::Strong, clean(&one.name)),
            cell(tone(one.state), one.state.title()),
            cell(Tone::Quiet, one.scope.title()),
            tools.into(),
            cell(Tone::Quiet, how.unwrap_or_default()),
        ]
    };
    let columns = [
        column("SERVER"),
        column("STATE"),
        column("FOR").optional(1),
        column("TOOLS").optional(2),
        column("RUNS").flexible().optional(3),
    ];
    let mut text = table(look, &columns, &all.iter().map(row).collect::<Vec<_>>());
    let mut said = Vec::new();
    for one in all {
        let help = one.state.help();
        if !help.is_empty() && !said.contains(&help) {
            said.push(help);
            text += &look.hint(&format!("{}: {help}", one.state.title()));
        }
    }
    text
}
