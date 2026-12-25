//! The `/murmur` skill: puts this Claude instance in the session or takes it out.

use std::time::Duration;

use murmur_client::Client;
use murmur_core::Label;
use murmur_proto::Request;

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
    Disable,
    Status,
}

fn parse(arguments: &str) -> Result<Action, AgentError> {
    let words: Vec<_> = arguments.split_whitespace().collect();
    Ok(match words.as_slice() {
        [] | ["on" | "enable"] => Action::Enable(None),
        ["off" | "disable"] => Action::Disable,
        ["status"] => Action::Status,
        ["on" | "enable", name] | [name] => Action::Enable(Some(name.parse()?)),
        _ => return Err(AgentError::UnknownSkillOption(arguments.trim().into())),
    })
}

/// Whether these words after `/murmur` are about this Claude instance itself.
pub fn is_about_instance(words: &str) -> bool {
    let first = words.split_whitespace().next();
    matches!(
        first,
        None | Some("on" | "off" | "enable" | "disable" | "status")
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
    let headline = match action {
        Action::Enable(name) => {
            let me = enable(&mut client, &session, name, title, &context.folder).await?;
            instances::write(
                context,
                &Note {
                    claude_session: session.clone(),
                    title: title.map(Into::into),
                },
            );
            format!("Enabled. This Claude instance is {me} until it is disabled or renamed.")
        }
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
    if let Some(me) = &me {
        text += &format!("\n{}\n", teammates(&status, me));
    }
    Ok(text)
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
        ] {
            assert_eq!(parse(typed), Ok(action), "{typed:?}");
        }
        for typed in ["Build", "a b", "off now", "$(id)"] {
            assert!(parse(typed).is_err(), "{typed:?}");
        }
    }
}
