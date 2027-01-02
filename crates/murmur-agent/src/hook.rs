//! Claude Code hooks. They must never block or break Claude, so every failure
//! ends in silence, and every wait for the daemon is short.

mod input;
mod limit;

use std::{io::Read, str::FromStr, time::Duration};

use murmur_client::Client;
use murmur_core::quote;
use murmur_proto::{Reply, Request, TurnEnd};
use serde_json::json;

pub(crate) use input::Input;

use crate::{
    AgentError, Context, Output,
    context::{Answer, within},
    drive, frame, handover, how,
    identity::{Identity, identify},
    instances::{self, Note},
    overview, permission, question, router_tools, seen, subagent, task_hook, text, title, told,
    transcript, typed, wait, woken,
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
    /// The texts about how the agent works, beside `SessionStart` and
    /// `UserPromptSubmit`.
    Context,
    SessionEnd,
    SubagentStart,
    SubagentStop,
    /// Any tool was used, by an agent or a subagent.
    ToolUsed,
    /// A command of an agent failed.
    ToolFailed,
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
            "context" => Self::Context,
            "interrupt" => Self::Interrupt,
            "session-end" => Self::SessionEnd,
            "subagent-start" => Self::SubagentStart,
            "subagent-stop" => Self::SubagentStop,
            "tool-used" => Self::ToolUsed,
            "tool-failed" => Self::ToolFailed,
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
    let read = stdin.lock().take(MAX_INPUT).read_to_end(&mut input);
    if let Some(done) = drive::hook(event, &input, context, &mut std::io::stdout()).await {
        return done.into();
    }
    match (event.parse(), read) {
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
        HookEvent::ToolUsed => {
            seen::used(&input, context);
            return subagent::used_tool(&input, context).await;
        }
        HookEvent::ToolFailed => {
            seen::failed(&input, context);
            Ok(Output::default())
        }
        HookEvent::SubagentStop => return subagent::stop(&input, context).await,
        HookEvent::StopFailure if !input.agent_id.is_empty() => {
            return subagent::failed(&input, context).await;
        }
        HookEvent::SessionStart => session_start(&input, context).await,
        HookEvent::Stop => task_hook::stop(&input, context).await,
        HookEvent::StopFailure => {
            let kind = input.error.as_str().unwrap_or("unknown");
            let until = limit::until(kind, &input);
            let kind = text::line(kind, 40);
            let turn = input.broken("Stopped by an error", TurnEnd::Error { kind, until });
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
            let reported = report(request, &input, context).await;
            match (event, reported) {
                (HookEvent::SubagentStart, Ok(_)) => how::for_subagent(&input, context).await,
                (_, reported) => reported,
            }
        }
        HookEvent::Context => how::hook(&input, context).await,
        HookEvent::Question => question::ask(&input, context).await,
        HookEvent::Answered => question::answered(&input, context).await,
        HookEvent::Permission => permission::ask(&input, context).await,
        HookEvent::SessionEnd => {
            if !matches!(input.reason.as_str(), "clear" | "resume") {
                instances::remove(context);
                told::forget(context);
                seen::forget(context);
                how::forget(context);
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
        launched(&mut client, input, context).await?;
        // Claude waits for a prompt now. A smaller context changes nothing: it comes during a
        // turn, or between two of them after `/compact`.
        if input.source != "compact" {
            client.request(&input.turn(false, false, None)).await?;
        }
        let identity = identify(&mut client, &input.session_id).await?;
        Ok((identity, client))
    })
    .await;
    note(input, context, found.is_ok());
    seen::begins(input, context);
    let (identity, mut client) = found?;
    transcript::tell(&mut client, input).await;
    let mut greeting = greeting(input, context, &identity);
    if context.texts.is_old_plugin {
        let how = how::all(&mut client, input, context, &identity.address).await;
        if quote::units(&greeting) + quote::units(&how) < frame::HOOK_BUDGET {
            greeting = greeting + "\n\n" + &how;
        } else {
            greeting +=
                "\n\nmurmur has texts about how you work. Read them now with the tool `context`.";
        }
    }
    let title = title::wanted(&mut client, input).await;
    Ok(title::add(
        add_context("SessionStart", &greeting),
        "SessionStart",
        title,
    ))
}

/// Tells an agent who it is and whom it can work with. `event` is the one of the
/// hook, or Claude Code takes nothing from it.
pub(crate) fn greet(input: &Input, context: &Context, identity: &Identity, event: &str) -> Output {
    add_context(event, &greeting(input, context, identity))
}

fn greeting(input: &Input, context: &Context, identity: &Identity) -> String {
    let me = &identity.address;
    if identity.status.router.is_group {
        return router_tools::intro(me);
    }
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
    greeting
}

async fn prompt(input: &Input, context: &Context) -> Result<Answer, AgentError> {
    typed::note(context, &input.session_id, &input.prompt);
    let by_user = input.is_from_user();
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
    let how = context.texts.is_old_plugin;
    let news = news(&mut client, input, context, how).await;
    transcript::tell(&mut client, input).await;
    let title = title::wanted(&mut client, input).await;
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
    let output = title::add(output, "UserPromptSubmit", title);
    Ok(match items.is_empty() {
        true => output.into(),
        false => Answer::with_messages(output, handing),
    })
}

/// What changed for this agent in its room, its work and its tasks. Empty if that
/// cannot be told now: then it is on the next turn, and messages never wait for it.
/// `with_how`: no other hook tells how it works on this turn.
pub(crate) async fn news(
    client: &mut Client,
    input: &Input,
    context: &Context,
    with_how: bool,
) -> String {
    let Ok(me) = within(NEWS_LIMIT, identify(client, &input.session_id)).await else {
        return String::new();
    };
    let mut news = told::news(context, &input.session_id, &me.status, &me.address);
    if with_how {
        let how = how::news(client, input, context, &me.address, how::BESIDE);
        let how = within(NEWS_LIMIT, async { Ok(how.await) }).await;
        news += &how.unwrap_or_default();
    }
    news + &told::time(context, &input.session_id, &me.status, &me.address)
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

pub(crate) fn add_context(event: &str, context: &str) -> Output {
    let output = json!({
        "hookSpecificOutput": { "hookEventName": event, "additionalContext": context }
    });
    Output {
        stdout: format!("{output}\n"),
        ..Output::default()
    }
}
