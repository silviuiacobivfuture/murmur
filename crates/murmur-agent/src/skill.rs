//! The `/murmur` skill: puts this Claude instance in the session or takes it out.

use std::time::Duration;

use murmur_client::Client;
use murmur_core::Label;
use murmur_proto::{Request, Status};

use crate::{
    AgentError, Context, Output,
    context::{status, within},
    identity::{enable, identify},
    instances::{self, Note},
    overview::{overview, teammates},
    text,
};

const LIMIT: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Enable(Option<Label>),
    /// In this session. An agent that is in another one stays there.
    In(String, Option<Label>),
    /// To this session, out of the one it is in.
    Move(String),
    Disable,
    Status,
}

fn parse(arguments: &str) -> Result<Action, AgentError> {
    let words: Vec<_> = arguments.split_whitespace().collect();
    Ok(match words.as_slice() {
        [] | ["on" | "enable"] => Action::Enable(None),
        ["off" | "disable"] => Action::Disable,
        ["status"] => Action::Status,
        // Without a session these would make an agent of that name.
        ["in" | "move"] => return Err(AgentError::UnknownSkillOption(arguments.trim().into())),
        ["in", session] => Action::In((*session).into(), None),
        ["in", session, name] => Action::In((*session).into(), Some(name.parse()?)),
        ["move", session] => Action::Move((*session).into()),
        ["on" | "enable", name] | [name] => Action::Enable(Some(name.parse()?)),
        _ => return Err(AgentError::UnknownSkillOption(arguments.trim().into())),
    })
}

/// Whether these words after `/murmur` are about this Claude instance itself.
pub fn is_about_instance(words: &str) -> bool {
    let first = words.split_whitespace().next();
    matches!(
        first,
        None | Some("on" | "off" | "enable" | "disable" | "status" | "in" | "move")
    )
}

/// Does what the Human typed after `/murmur`. Errors are printed for Claude to pass on, with exit code 0,
/// because Claude Code drops the output of a skill's command that fails.
pub async fn run_skill(arguments: &str, context: &Context) -> Output {
    let text = match within(LIMIT, act(arguments, context)).await {
        Ok(text) => text,
        Err(error) => format!("{}\n", error.failure()),
    };
    Output {
        stdout: text,
        ..Output::default()
    }
}

async fn enabled(
    client: &mut Client,
    session: &str,
    name: Option<Label>,
    title: Option<&str>,
    context: &Context,
    is_moved: bool,
) -> Result<String, AgentError> {
    let me = enable(client, session, name, title, &context.folder, is_moved).await?;
    let note = Note {
        claude_session: session.into(),
        title: title.map(Into::into),
        ..Note::default()
    };
    instances::write(context, &note);
    let done = if is_moved { "Moved" } else { "Enabled" };
    Ok(format!(
        "{done}. This Claude instance is {me} until it is disabled or renamed."
    ))
}

async fn act(arguments: &str, context: &Context) -> Result<String, AgentError> {
    let action = parse(arguments)?;
    let note = instances::read(context);
    let session = context
        .claude_session
        .clone()
        .or_else(|| note.as_ref().map(|note| note.claude_session.clone()))
        .ok_or(AgentError::NoInstance)?;
    // Noted by the hook that saw the Human type /murmur.
    let title = note
        .filter(|note| note.claude_session == session)
        .and_then(|note| note.title);
    let mut client = Client::connect(&context.socket).await?;
    let title = title.as_deref();
    let is_moved = matches!(action, Action::Move(_));
    if let Action::In(session, _) | Action::Move(session) = &action {
        let session = session.clone();
        client.request(&Request::Select { session }).await?;
    }
    let headline = match action {
        Action::Enable(name) | Action::In(_, name) => {
            enabled(&mut client, &session, name, title, context, is_moved).await?
        }
        Action::Move(_) => enabled(&mut client, &session, None, title, context, is_moved).await?,
        Action::Disable => {
            let request = Request::DisableAgent {
                claude_session: session.clone(),
            };
            return match client.request(&request).await.map_err(AgentError::from) {
                Ok(_) => Ok(
                    "Disabled. This Claude instance left the murmur session and gets no more \
                             messages. Use /murmur to enable it again.\n"
                        .into(),
                ),
                Err(error) if error.is_not_enabled() => {
                    Ok("This Claude instance was not enabled. Use /murmur to enable it.\n".into())
                }
                Err(error) => Err(error),
            };
        }
        Action::Status => "Status of this Claude instance.".into(),
    };
    let found = identify(&mut client, &session).await;
    let (me, status) = match found {
        Ok(identity) => (Some(identity.address), identity.status),
        Err(error) if error.is_not_enabled() => (None, status(&mut client).await?),
        Err(error) => return Err(error),
    };
    let mut text = format!(
        "{headline}\n\n{}",
        overview(&status, me.as_ref(), text::now())
    );
    if status.sessions.len() > 1 {
        text += &sessions(&status);
    }
    if let Some(me) = &me {
        text += &format!("\n{}\n", teammates(&status, me));
    }
    Ok(text)
}

/// The others this machine is in, since an agent is in only one.
fn sessions(status: &Status) -> String {
    let mut out = String::from("\nSessions of this machine\n");
    for session in &status.sessions {
        let owner = match (session.is_own, &session.owner) {
            (true, _) => "of your Human".into(),
            (false, Some(owner)) => format!("of {owner}, who invited your Human"),
            (false, None) => "of another Human".into(),
        };
        let here = if session.is_shown { ", this one" } else { "" };
        out += &format!("  {}: {owner}{here}\n", session.name);
    }
    out + "The Human can type `/murmur move <session>` here to move this instance.\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_are_understood() {
        let name = |name: &str| Action::Enable(Some(name.parse().unwrap()));
        for (typed, action) in [
            ("", Action::Enable(None)),
            (" on ", Action::Enable(None)),
            ("off", Action::Disable),
            ("status", Action::Status),
            ("build-box", name("build-box")),
            ("on status", name("status")),
            ("in work", Action::In("work".into(), None)),
            ("in work me", Action::In("work".into(), "me".parse().ok())),
            ("move work", Action::Move("work".into())),
        ] {
            assert_eq!(parse(typed), Ok(action), "{typed:?}");
        }
        for typed in ["Build", "a b", "move", "move a b", "off now", "$(id)"] {
            assert!(parse(typed).is_err(), "{typed:?}");
        }
    }
}
