//! Gives the conversation the name that the Human chose for its agent, so that they can
//! resume it by that name.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{Reply, Request, TitleAsk};
use serde_json::{Value, json};

use crate::{Output, context::within, hook::Input};

/// The name can wait for the next turn, and Claude must not wait for it.
const LIMIT: Duration = Duration::from_millis(500);

/// `None` if the conversation has its name, or if that cannot be told now.
pub(crate) async fn wanted(client: &mut Client, input: &Input) -> Option<String> {
    let request = Request::Title(TitleAsk {
        claude_session: input.session_id.clone(),
    });
    let asked = async { Ok(client.request(&request).await?) };
    match within(LIMIT, asked).await {
        Ok(Reply::Title { title }) => title,
        _ => None,
    }
}

/// `event` is the one of the hook, or Claude Code takes nothing from it.
pub(crate) fn add(output: Output, event: &str, title: Option<String>) -> Output {
    let Some(title) = title else { return output };
    let mut told: Value = serde_json::from_str(&output.stdout).unwrap_or_else(|_| json!({}));
    told["hookSpecificOutput"]["hookEventName"] = event.into();
    told["hookSpecificOutput"]["sessionTitle"] = title.into();
    Output {
        stdout: format!("{told}\n"),
        ..output
    }
}
