//! The connection of murmur's plugin in one Claude, over which the Human's orders go. What
//! it says counts only for the Claude session that it names, and opens nothing.

use std::sync::Arc;

use murmur_client::ClientError;
use murmur_proto::{
    Activity, AgentCommand, ClaudeScreen, CommandSource, DriveOrder, DriveReply, FoundCommand,
    LiveParts, MAX_COMMANDS, MAX_LISTED, MAX_RUN_TEXT, Reply, Request, RunEnd, RunState, Told,
    usable,
};

use super::kept;
use crate::{
    DaemonError, DriveError,
    hub::{Hub, now},
    limits,
    lines::Lines,
};

/// The longest text about one command.
const MAX_ABOUT: usize = 400;
const MAX_NAME: usize = 200;
/// Of all MCP servers of one Claude.
const MAX_TOOLS: usize = 2_000;
/// Claude Code knows three.
const MAX_WINDOWS: usize = 10;

/// Serves the plugin until it goes. Its first order is what the Human chose before.
pub(crate) async fn listen(
    hub: &Arc<Hub>,
    lines: &mut Lines,
    claude_session: &str,
    told: Told,
) -> Result<(), ClientError> {
    let is_agent = hub.with(|active| {
        let names = active.engine.agents_where(|id| id == claude_session);
        Ok::<_, DaemonError>(!names.is_empty())
    });
    if !is_agent.unwrap_or(false) {
        return lines.write(&Reply::Drive(DriveReply::Nobody)).await;
    }
    let state = &hub.fleet.drive;
    let (number, mut orders) = state.begin(claude_session);
    let begun = tell(hub, claude_session, told)
        // Whatever was open belongs to a listener that is gone.
        .and_then(|()| lost(hub, claude_session))
        .and_then(|()| hub.with(|active| kept::of(&active.engine, claude_session)));
    let served = async {
        let tunes = match begun {
            Ok(kept) => kept.tunes,
            Err(error) => return lines.write(&Reply::Failed(error.failure())).await,
        };
        let order = |order| Reply::Drive(DriveReply::Order(order));
        lines.write(&order(DriveOrder::Tune(tunes))).await?;
        loop {
            tokio::select! {
                next = orders.recv() => {
                    // A newer one is there now.
                    let Some(next) = next else {
                        return Err(ClientError::Disconnected);
                    };
                    lines.write(&order(next)).await?;
                }
                // It says nothing here until it ends.
                _ = lines.read::<Request>() => return Err(ClientError::Disconnected),
            }
        }
    };
    let ended = served.await;
    if state.end(claude_session, number) {
        if let Err(error) = lost(hub, claude_session) {
            hub.problem(&error);
        }
        state.touch(claude_session);
        hub.changed();
    }
    ended
}

/// Nobody knows any more how the open ones went. None of them is ever sent again.
pub(super) fn lost(hub: &Hub, claude_session: &str) -> Result<(), DaemonError> {
    hub.with(|active| {
        kept::change(&active.engine, claude_session, |kept| {
            kept.lose();
            Ok(())
        })
    })
}

pub(super) fn tell(hub: &Hub, claude_session: &str, told: Told) -> Result<(), DaemonError> {
    require(hub, claude_session)?;
    if told.dropped {
        hub.with(|active| {
            kept::change(&active.engine, claude_session, |kept| {
                kept.tunes.agent = murmur_proto::Tune::default();
                kept.by_restart = false;
                Ok(())
            })
        })?;
    }
    hub.with(|active| limits::count(&active.engine, claude_session, &told))?;
    hub.fleet.drive.learn(claude_session, |known| {
        if let Some(plan) = told.plan {
            known.plan = plan.into_iter().take(MAX_WINDOWS).collect();
        }
        if let Some(parts) = told.parts {
            known.parts = Some(checked(parts));
        }
        if let Some(own) = told.own {
            known.own = own;
        }
        if let Some(commands) = told.commands {
            known.commands = commands
                .into_iter()
                .take(MAX_COMMANDS)
                .filter_map(command)
                .collect();
        }
        if let Some(subagents) = told.subagents {
            known.subagents = subagents;
        }
    });
    hub.changed();
    Ok(())
}

fn command(found: FoundCommand) -> Option<AgentCommand> {
    let name = found.name.trim().trim_start_matches('/');
    if name.is_empty() || name.len() > MAX_NAME || name.contains(char::is_whitespace) {
        return None;
    }
    let source = CommandSource::from_word(&found.source);
    let about = &found.description[..found.description.floor_char_boundary(MAX_ABOUT)];
    let screen = (source == CommandSource::BuiltIn)
        .then(|| ClaudeScreen::of_command(name))
        .flatten()
        .filter(|screen| is_there(*screen));
    Some(AgentCommand {
        name: name.to_owned(),
        about: about.to_owned(),
        source,
        usable: usable(name, source),
        screen,
    })
}

/// The screens of murmur that stand for a panel of Claude Code.
fn is_there(screen: ClaudeScreen) -> bool {
    matches!(
        screen,
        ClaudeScreen::Context | ClaudeScreen::Usage | ClaudeScreen::Status
    )
}

/// The module runs beside other programs, so what it says is cut to what can be true.
fn checked(mut parts: LiveParts) -> LiveParts {
    let is_plain = |text: &String| text.len() <= MAX_NAME && !text.contains(char::is_control);
    for list in [&mut parts.servers, &mut parts.plugins] {
        list.truncate(MAX_LISTED);
        list.retain(|one| {
            !one.name.is_empty()
                && [&one.name, &one.scope, &one.state]
                    .into_iter()
                    .all(is_plain)
        });
    }
    for text in [&mut parts.version, &mut parts.mode] {
        if !is_plain(text) {
            text.clear();
        }
    }
    let mut space = MAX_TOOLS;
    parts.tools.retain(|server, tools| {
        tools.retain(is_plain);
        tools.truncate(space);
        space -= tools.len();
        is_plain(server) && !tools.is_empty()
    });
    parts
}

/// How far a command is. Only one that was run in this very conversation can change, and
/// one that is done stays as it is.
pub(super) fn ran(
    hub: &Hub,
    claude_session: &str,
    id: &str,
    how: RunEnd,
) -> Result<(), DaemonError> {
    require(hub, claude_session)?;
    hub.with(|active| {
        kept::change(&active.engine, claude_session, |kept| {
            let run = kept.runs.iter_mut().find(|run| run.id == id);
            let run = run.filter(|run| match &run.state {
                RunState::Done { .. } => false,
                RunState::Failed { failure, .. } => failure.code == "drive.lost",
                RunState::Waits | RunState::Works => true,
            });
            let Some(run) = run else {
                return Ok(());
            };
            run.state = match how {
                RunEnd::Works => RunState::Works,
                RunEnd::Done { text } => {
                    let cut = text.floor_char_boundary(MAX_RUN_TEXT);
                    RunState::Done {
                        is_cut: cut < text.len(),
                        text: text[..cut].to_owned(),
                        at: now(),
                    }
                }
                RunEnd::Moved => kept::failed(&DriveError::Moved("the agent".into()).into()),
                RunEnd::Failed { why } => {
                    let why = why[..why.floor_char_boundary(MAX_ABOUT)].to_owned();
                    let command = run.command.clone();
                    kept::failed(&DriveError::Failed { command, why }.into())
                }
            };
            Ok(())
        })
    })?;
    hub.fleet.drive.touch(claude_session);
    hub.changed();
    hub.tell(Activity::HistoryChanged);
    Ok(())
}

/// Nothing is kept about Claudes that are no agents.
fn require(hub: &Hub, claude_session: &str) -> Result<(), DaemonError> {
    hub.with(|active| active.engine.address(claude_session).map(|_| ()))
}
