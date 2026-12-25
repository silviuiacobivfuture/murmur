//! What a paired phone may ask for. Each request has its own type here, so the
//! page can never pass anything else on to the daemon.

use std::time::SystemTime;

use murmur_core::{Address, Label, Policy, Recipient, Timestamp};
use murmur_proto::{EntryId, Event, Item, Reply, Request, Scope, Sender, Status};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    WebError,
    codes::unix_millis,
    daemon::{Daemon, unexpected},
    hub::{Hub, Problem},
    respond::{Response, done, json},
};

const MAX_PAGE: u16 = 100;
/// Longer texts in the history are cut, so one large clip cannot stall a phone.
/// Messages waiting for approval are always shown whole.
const MAX_TEXT: usize = 4_000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Decide {
    message: EntryId,
    allow: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPolicy {
    scope: Scope,
    policy: Option<Policy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetTeam {
    team: Label,
    agent: Address,
    member: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Send {
    to: Recipient,
    text: String,
    reply_to: Option<EntryId>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Rename {
    machine: Label,
    name: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Dismiss {
    agent: Address,
}

impl From<Rename> for Request {
    fn from(Rename { machine, name }: Rename) -> Self {
        Self::RenameMachine { machine, name }
    }
}

impl From<Dismiss> for Request {
    fn from(Dismiss { agent }: Dismiss) -> Self {
        Self::DismissAgent { agent }
    }
}

impl From<Decide> for Request {
    fn from(Decide { message, allow }: Decide) -> Self {
        Self::Decide {
            message,
            allow,
            note: String::new(),
        }
    }
}

impl From<SetPolicy> for Request {
    fn from(SetPolicy { scope, policy }: SetPolicy) -> Self {
        Self::SetPolicy { scope, policy }
    }
}

impl From<SetTeam> for Request {
    fn from(request: SetTeam) -> Self {
        Self::SetTeam {
            team: request.team,
            agent: request.agent,
            member: request.member,
        }
    }
}

impl From<Send> for Request {
    fn from(request: Send) -> Self {
        Self::Send {
            from: Sender::User,
            to: request.to,
            text: request.text,
            files: Vec::new(),
            reply_to: request.reply_to,
            why: String::new(),
            next: String::new(),
            together: true,
        }
    }
}

/// Reads a request of type `T` and forwards it.
pub(crate) async fn forward<T>(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError>
where
    T: DeserializeOwned + Into<Request>,
{
    match daemon.ask(&parse::<T>(body)?.into()).await? {
        Reply::Done => Ok(done()),
        Reply::Sent { messages } => json(&messages),
        _ => Err(unexpected()),
    }
}

pub(crate) fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, WebError> {
    serde_json::from_slice(body).map_err(|error| WebError::Invalid(error.to_string()))
}

#[derive(Serialize)]
struct Overview {
    /// Lets the page show correct durations when the phone's clock is wrong.
    now: u64,
    status: Status,
    problems: Vec<Problem>,
}

pub(crate) async fn status(daemon: &Daemon, hub: &Hub) -> Result<Response, WebError> {
    let status = daemon.status().await?;
    json(&Overview {
        now: unix_millis(SystemTime::now()),
        status,
        problems: hub.problems(),
    })
}

pub(crate) async fn history(daemon: &Daemon, query: Option<&str>) -> Result<Response, WebError> {
    let (before, limit) = page(query.unwrap_or_default())?;
    match daemon.ask(&Request::History { before, limit }).await? {
        Reply::Items { mut items } => {
            items.iter_mut().for_each(shorten);
            json(&items)
        }
        _ => Err(unexpected()),
    }
}

/// Reads `limit=50&before=<millis>.<counter>`.
fn page(query: &str) -> Result<(Option<Timestamp>, u16), WebError> {
    let bad = || WebError::Invalid("the history position is not valid".into());
    let (mut before, mut limit) = (None, MAX_PAGE);
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        match pair.split_once('=').ok_or_else(bad)? {
            ("limit", value) => limit = value.parse::<u16>().map_err(|_| bad())?,
            ("before", value) => {
                let (millis, counter) = value.split_once('.').ok_or_else(bad)?;
                before = Some(Timestamp {
                    millis: millis.parse().map_err(|_| bad())?,
                    counter: counter.parse().map_err(|_| bad())?,
                });
            }
            _ => return Err(bad()),
        }
    }
    Ok((before, limit.clamp(1, MAX_PAGE)))
}

fn shorten(item: &mut Item) {
    let text = match &mut item.event {
        Event::Message(message) => &mut message.text,
        Event::Answer(answer) => &mut answer.text,
        Event::ClipText(text) => text,
        _ => return,
    };
    if let Some((end, _)) = text.char_indices().nth(MAX_TEXT) {
        text.truncate(end);
        text.push_str("\n… (cut short; the rest is on the computer)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_positions_are_parsed_strictly() {
        let before = Some(Timestamp {
            millis: 12,
            counter: 3,
        });
        assert_eq!(page("before=12.3&limit=20"), Ok((before, 20)));
        assert_eq!(page("limit=9999"), Ok((None, MAX_PAGE)));
        assert_eq!(page(""), Ok((None, MAX_PAGE)));
        for bad in ["before=12", "limit=-1", "x=1", "before"] {
            assert!(page(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn unknown_fields_and_other_requests_are_refused() {
        for body in [
            r#"{"request":"leave"}"#,
            r#"{"to":"a@b","text":"x","reply_to":null,"from":{"agent":"c"}}"#,
            r#"{"to":"a@b","text":"x","reply_to":null,"files":["/etc/passwd"]}"#,
        ] {
            assert!(parse::<Send>(body.as_bytes()).is_err(), "{body}");
        }
    }
}
