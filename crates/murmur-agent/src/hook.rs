//! Claude Code hooks. They must never block or break Claude, so every failure
//! ends in silence, and every wait for the daemon is short.

use std::{io::Read, str::FromStr, time::Duration};

use murmur_client::Client;
use murmur_proto::{OWN_PROMPT, Reply, Request};
use serde::Deserialize;
use serde_json::json;
use tokio::time::Instant;

use crate::{
    AgentError, Context, Output,
    context::{Answer, within},
    frame, handover,
    identity::identify,
    instances::{self, Note},
    overview, permission, question, transcript, typed, wait,
};

const LIMIT: Duration = Duration::from_secs(2);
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
            "question" => Self::Question,
            "answered" => Self::Answered,
            "permission" => Self::Permission,
            "handover" => Self::Handover,
            _ => return Err(()),
        })
    }
}

/// The fields murmur uses. Any event may carry a title, though Claude Code
/// documents it only for `SessionStart` and `UserPromptSubmit`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Input {
    pub(crate) session_id: String,
    pub(crate) session_title: Option<String>,
    source: String,
    pub(crate) cwd: String,
    reason: String,
    prompt: String,
    last_assistant_message: Option<String>,
    agent_id: String,
    agent_type: String,
    pub(crate) tool_name: String,
    pub(crate) tool_input: serde_json::Value,
    pub(crate) tool_response: serde_json::Value,
    pub(crate) transcript_path: Option<String>,
}

impl Input {
    pub(crate) fn title(&self) -> Option<&str> {
        self.session_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
    }

    pub(crate) fn turn(&self, working: bool, by_user: bool, activity: Option<String>) -> Request {
        Request::Turn {
            claude_session: self.session_id.clone(),
            working,
            by_user,
            activity,
            title: self.title().map(Into::into),
            answer: None,
        }
    }

    /// The end of a turn, with what Claude said last. The daemon passes that on
    /// only if the turn answers a message the Human sent through murmur.
    pub(crate) fn ended(&self) -> Request {
        let mut turn = self.turn(false, false, Some(String::new()));
        if let Request::Turn { answer, .. } = &mut turn {
            answer.clone_from(&self.last_assistant_message);
        }
        turn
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
    let Ok(input) = serde_json::from_slice::<Input>(input) else {
        return Answer::default();
    };
    if input.session_id.is_empty() {
        return Answer::default();
    }
    let done = match event {
        // These two hand messages over.
        HookEvent::UserPromptSubmit => {
            return prompt(&input, context).await.unwrap_or_default();
        }
        HookEvent::Wait => return wait::wait(&input, context).await,
        HookEvent::SessionStart => session_start(&input, context).await,
        HookEvent::Stop => report(input.ended(), &input, context).await,
        HookEvent::StopFailure => {
            let turn = input.turn(false, false, Some("Stopped by an error".into()));
            report(turn, &input, context).await
        }
        HookEvent::Interrupt => {
            let turn = input.turn(false, false, Some("Interrupted by the Human".into()));
            report(turn, &input, context).await
        }
        HookEvent::SubagentStart | HookEvent::SubagentStop => {
            let request = Request::Subagent {
                claude_session: input.session_id.clone(),
                id: input.agent_id.clone(),
                kind: input.agent_type.clone(),
                running: event == HookEvent::SubagentStart,
            };
            report(request, &input, context).await
        }
        HookEvent::Question => question::ask(&input, context).await,
        HookEvent::Answered => question::answered(&input, context).await,
        HookEvent::Permission => permission::ask(&input, context).await,
        HookEvent::Handover => handover::take(&input, context).await,
        HookEvent::SessionEnd => {
            if !matches!(input.reason.as_str(), "clear" | "resume") {
                instances::remove(context);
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
    let me = &identity.address;
    let context = format!(
        "murmur: you are the agent {me}, one of the Claude agents working together \
         in a room. The Human is your user. {} {} The Human may rename agents and change teams, so look addresses up with \
         murmur's status tool when you need them.",
        overview::policy(&identity.status, me),
        overview::teammates(&identity.status, me),
    );
    Ok(add_context("SessionStart", &context))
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
    let limit = Instant::now() + LIMIT;
    let known = within(LIMIT, async {
        let mut client = Client::connect(&context.socket).await?;
        launched(&mut client, input, context).await?;
        client.request(&turn).await?;
        Ok(client)
    })
    .await;
    note(input, context, known.is_ok());
    transcript::tell(&mut known?, input).await;
    // Last, so that nothing comes between the messages and Claude. On a
    // connection of its own, since `tell` can end the other one.
    let request = Request::Receive {
        claude_session: input.session_id.clone(),
    };
    let (items, client) = within(limit.duration_since(Instant::now()), async {
        let mut client = Client::connect(&context.socket).await?;
        match client.take(&request).await? {
            Reply::Items { items } => Ok((items, client)),
            _ => Err(AgentError::UnexpectedReply),
        }
    })
    .await?;
    if items.is_empty() {
        return Ok(Answer::default());
    }
    let messages = frame::messages(&items, frame::HOOK_BUDGET);
    let output = if messages.is_empty() {
        Output::default()
    } else {
        let context = format!("New murmur messages, separate from the Human's prompt:\n{messages}");
        add_context("UserPromptSubmit", &context)
    };
    Ok(Answer::with_messages(output, client))
}

/// Lets the daemon find the `murmur claude` that can restart this instance.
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
