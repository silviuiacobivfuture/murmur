//! Claude Code hooks. They must never block or break Claude, so every failure
//! ends in silence, and every wait for the daemon is short.

mod input;

use std::{io::Read, str::FromStr, time::Duration};

use murmur_client::Client;
use murmur_proto::{OWN_PROMPT, Reply, Request, TurnEnd};
use serde_json::json;

pub(crate) use input::Input;

use crate::{
    AgentError, Context, Output,
    context::{Answer, within},
    frame, handover,
    identity::{Identity, identify},
    instances::{self, Note},
    overview, permission, question, subagent, task_hook, text, told, transcript, typed, wait,
    woken,
};

const LIMIT: Duration = Duration::from_secs(2);
const NEWS_LIMIT: Duration = Duration::from_secs(1);
/// Claude Code gives hooks little time while it exits.
const END_LIMIT: Duration = Duration::from_millis(500);
const MAX_INPUT: u64 = 32 * 1024 * 1024;

/// The events in the plugin's hooks.json, and those of Claudes that murmur starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    SessionStart,
    UserPromptSubmit,
    Stop,
    /// The second hook of `Stop` and `SessionStart`, which waits in the
    /// background for a message. A Claude that was opened again may have some.
    Wait,
    StopFailure,
    Interrupt,
    SessionEnd,
    SubagentStart,
    SubagentStop,
    /// Any tool was used, by an agent or a subagent.
    ToolUsed,
    /// Claude Code shows a question with choices.
    Question,
    /// Such a question was answered, wherever that was.
    Answered,
    /// Claude Code asks whether it may use a tool. Only Claudes that murmur
    /// started have this hook and the next one.
    Permission,
    /// Such a Claude begins.
    Handover,
}

impl FromStr for HookEvent {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, ()> {
        Ok(match value {
            "session-start" => Self::SessionStart,
            "user-prompt-submit" => Self::UserPromptSubmit,
            "stop" => Self::Stop,
            "wait" => Self::Wait,
            "stop-failure" => Self::StopFailure,
            "interrupt" => Self::Interrupt,
            "session-end" => Self::SessionEnd,
            "subagent-start" => Self::SubagentStart,
            "subagent-stop" => Self::SubagentStop,
            "tool-used" => Self::ToolUsed,
            "question" => Self::Question,
            "answered" => Self::Answered,
            "permission" => Self::Permission,
            "handover" => Self::Handover,
            _ => return Err(()),
        })
    }
}

/// `murmur hook <event>`: reads the hook's input from stdin. An unknown event,
/// as a newer plugin might send, does nothing.
pub async fn run_hook(event: &str, context: &Context) -> Answer {
    let stdin = std::io::stdin();
    if std::io::IsTerminal::is_terminal(&stdin) {
        let stderr = "`murmur hook` is run by Claude Code. Install the plugin to use it.\n";
        return Answer::from(Output {
            stderr: stderr.into(),
            ..Output::default()
        });
    }
    let mut input = Vec::new();
    match (
        event.parse(),
        stdin.lock().take(MAX_INPUT).read_to_end(&mut input),
    ) {
        (Ok(event), Ok(_)) => answer_hook(event, &input, context).await,
        _ => Answer::default(),
    }
}

/// As `run_hook`, with the input given, for something that surely gets the output.
pub async fn handle_hook(event: HookEvent, input: &[u8], context: &Context) -> Output {
    let answer = answer_hook(event, input, context).await;
    let output = answer.output.clone();
    answer.printed().await;
    output
}

/// As `run_hook`, with the input given.
pub async fn answer_hook(event: HookEvent, input: &[u8], context: &Context) -> Answer {
    // Runs after every tool, and concerns only subagents.
    if event == HookEvent::ToolUsed && !subagent::may_be_in_one(input) {
        return Answer::default();
    }
    let Ok(input) = serde_json::from_slice::<Input>(input) else {
        return Answer::default();
    };
    if input.session_id.is_empty() {
        return Answer::default();
    }
    let done = match event {
        // These hand something over.
        HookEvent::UserPromptSubmit => {
            return prompt(&input, context).await.unwrap_or_default();
        }
        // Its next `Stop` waits instead.
        HookEvent::Wait if input.hook_event_name == "SessionStart" && !context.has_terminal => {
            Ok(Output::default())
        }
        HookEvent::Wait => return wait::wait(&input, context).await,
        HookEvent::Handover => {
            return handover::take(&input, context).await.unwrap_or_default();
        }
        HookEvent::ToolUsed => return subagent::used_tool(&input, context).await,
        HookEvent::SubagentStop => return subagent::stop(&input, context).await,
        HookEvent::StopFailure if !input.agent_id.is_empty() => {
            return subagent::failed(&input, context).await;
        }
        HookEvent::SessionStart => session_start(&input, context).await,
        HookEvent::Stop => task_hook::stop(&input, context).await,
        HookEvent::StopFailure => {
            let kind = input.error.as_str().unwrap_or("unknown");
            let kind = text::line(kind, 40);
            let turn = input.broken("Stopped by an error", TurnEnd::Error { kind });
            report(turn, &input, context).await
        }
        HookEvent::Interrupt => {
            let turn = input.broken("Interrupted by the Human", TurnEnd::Interrupted);
            report(turn, &input, context).await
        }
        HookEvent::SubagentStart => {
            let request = Request::Subagent {
                claude_session: input.session_id.clone(),
                id: input.agent_id.clone(),
                kind: input.agent_type.clone(),
                running: true,
            };
            report(request, &input, context).await
        }
        HookEvent::Question => question::ask(&input, context).await,
        HookEvent::Answered => question::answered(&input, context).await,
        HookEvent::Permission => permission::ask(&input, context).await,
        HookEvent::SessionEnd => {
            if !matches!(input.reason.as_str(), "clear" | "resume") {
                instances::remove(context);
                told::forget(context);
                woken::take(context, &input.session_id);
            }
            ended(&input, context).await
        }
    };
    done.unwrap_or_default().into()
}

async fn ended(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let request = Request::AgentOffline {
        claude_session: input.session_id.clone(),
    };
    within(END_LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        Ok(client.request(&request).await?)
    })
    .await?;
    Ok(Output::default())
}

async fn session_start(input: &Input, context: &Context) -> Result<Output, AgentError> {
    let found = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        // Compaction happens during a turn. Otherwise Claude waits for a prompt.
        let working = input.source == "compact";
        launched(&mut client, input, context).await?;
        client.request(&input.turn(working, false, None)).await?;
        let identity = identify(&mut client, &input.session_id).await?;
        Ok((identity, client))
    })
    .await;
    note(input, context, found.is_ok());
    let (identity, mut client) = found?;
    transcript::tell(&mut client, input).await;
    Ok(greet(input, context, &identity, "SessionStart"))
}

/// Tells an agent who it is and whom it can work with. `event` is the one of the
/// hook, or Claude Code takes nothing from it.
pub(crate) fn greet(input: &Input, context: &Context, identity: &Identity, event: &str) -> Output {
    let me = &identity.address;
    let work = told::all(context, &input.session_id, &identity.status, me);
    let mut greeting = format!(
        "murmur: you are the agent {me}, one of the Claude agents working together \
         in a room. The Human is your user. {} {} The Human may rename agents, so look addresses up with \
         murmur's status tool when you need them.",
        overview::policy(&identity.status, me),
        overview::teammates(&identity.status, me),
    );
    // Only with the longest names in all places.
    let space = frame::HOOK_BUDGET.saturating_sub(work.len() + 2);
    greeting.truncate(greeting.floor_char_boundary(space));
    if !work.is_empty() {
        greeting = greeting + "\n\n" + &work;
    }
    add_context(event, &greeting)
}

async fn prompt(input: &Input, context: &Context) -> Result<Answer, AgentError> {
    typed::note(context, &input.session_id, &input.prompt);
    let by_user = is_from_user(&input.prompt);
    // What the Human types here stays here: other machines only see that it works.
    let activity = if by_user {
        "Working in its own Claude session"
    } else {
        "Handling a notification"
    };
    let turn = input.turn(true, by_user, Some(activity.into()));
    // Messages come after the turn then, as there is no room for both.
    if let Some(answer) = handover::missed(input, context).await {
        let _ = report(turn, input, context).await;
        return Ok(answer);
    }
    let request = Request::Receive {
        claude_session: input.session_id.clone(),
    };
    let received = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        launched(&mut client, input, context).await?;
        client.request(&turn).await?;
        // On a connection of their own, since any further request on it would
        // confirm the messages before Claude has them.
        let mut handing = Client::connect(&context.socket).await?;
        match handing.take(&request).await? {
            Reply::Items { items } => Ok((items, handing, client)),
            _ => Err(AgentError::UnexpectedReply),
        }
    })
    .await;
    note(input, context, received.is_ok());
    let (items, handing, mut client) = received?;
    let news = news(&mut client, input, context).await;
    transcript::tell(&mut client, input).await;
    let messages = frame::messages(&items, frame::HOOK_BUDGET.saturating_sub(news.len()));
    let mut said = news;
    if !messages.is_empty() {
        said += "New murmur messages, separate from the Human's prompt:\n";
        said += &messages;
    }
    let output = match said.is_empty() {
        true => Output::default(),
        false => add_context("UserPromptSubmit", &said),
    };
    Ok(match items.is_empty() {
        true => output.into(),
        false => Answer::with_messages(output, handing),
    })
}

/// What changed for this agent in its room, its work and its tasks. Empty if that
/// cannot be told now: then it is on the next turn, and messages never wait for it.
pub(crate) async fn news(client: &mut Client, input: &Input, context: &Context) -> String {
    let found = within(NEWS_LIMIT, identify(client, &input.session_id)).await;
    found.map_or(String::new(), |me| {
        told::news(context, &input.session_id, &me.status, &me.address)
    })
}

/// Lets the daemon find the `murmur claude` that can restart or end this instance.
pub(crate) async fn launched(
    client: &mut Client,
    input: &Input,
    context: &Context,
) -> Result<(), AgentError> {
    if let Some(launcher) = &context.launcher {
        let request = Request::Launched {
            claude_session: input.session_id.clone(),
            launcher: launcher.clone(),
        };
        client.request(&request).await?;
    }
    Ok(())
}

async fn report(turn: Request, input: &Input, context: &Context) -> Result<Output, AgentError> {
    let mut client = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        client.request(&turn).await?;
        Ok(client)
    })
    .await?;
    transcript::tell(&mut client, input).await;
    Ok(Output::default())
}

/// Instances that never used murmur leave no trace. An existing note is kept
/// up to date, because it may be about the session this process was in before.
fn note(input: &Input, context: &Context, enabled: bool) {
    let calls_skill = input
        .prompt
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .any(|word| matches!(word, "/murmur" | "/murmur:murmur"));
    if enabled || calls_skill || instances::read(context).is_some() {
        let note = Note {
            claude_session: input.session_id.clone(),
            title: input.title().map(Into::into),
            ..Note::default()
        };
        instances::write(context, &note);
    }
}

/// Claude Code also submits prompts of its own, for example when a background
/// task ends. They must not reset the limit on messages between agents.
fn is_from_user(prompt: &str) -> bool {
    const NOT_FROM_USER: [&str; 8] = [
        "<system-reminder",
        "<system-note",
        "<task-notification",
        "<cross-session-message",
        "<agent-message",
        "<wake",
        "<relay",
        "Stop hook",
    ];
    let start = prompt.trim_start();
    // Some of them have a label in brackets first.
    let tag = match start
        .strip_prefix('[')
        .and_then(|rest| rest.split_once(']'))
    {
        Some((label, rest)) if label.len() <= 80 => rest.trim_start(),
        _ => start,
    };
    let is_internal = |text: &str| NOT_FROM_USER.iter().any(|name| text.starts_with(name));
    !start.starts_with(OWN_PROMPT)
        && !is_internal(start)
        && !is_internal(tag)
        && !prompt.contains("<murmur-message ")
}

pub(crate) fn add_context(event: &str, context: &str) -> Output {
    let output = json!({
        "hookSpecificOutput": { "hookEventName": event, "additionalContext": context }
    });
    Output {
        stdout: format!("{output}\n"),
        ..Output::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_user_counts_as_the_user() {
        for prompt in ["Fix the login", "[draft] fix it", "<div> is not closed", ""] {
            assert!(is_from_user(prompt), "{prompt:?}");
        }
        for prompt in [
            "<task-notification>\n<task-id>1</task-id>",
            " [agent] <cross-session-message from=\"x\">",
            "[murmur] This Claude session was asleep",
            "Stop hook feedback: <murmur-message id=\"a-1\"",
        ] {
            assert!(!is_from_user(prompt), "{prompt:?}");
        }
    }
}
