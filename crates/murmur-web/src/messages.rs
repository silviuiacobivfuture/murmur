//! What the Human does with their own messages, and with files on their way.

use murmur_core::Address;
use murmur_proto::{EntryId, MessageAsk, Reply, Request, SubagentAsk, TransferAsk};
use serde::Deserialize;

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    respond::{Response, done, json},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TakeBack {
    messages: Vec<EntryId>,
}

/// With other words, if there is a text.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Again {
    messages: Vec<EntryId>,
    #[serde(default)]
    text: Option<String>,
}

/// To one subagent of an agent.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Tell {
    agent: Address,
    subagent: String,
    text: String,
    #[serde(default)]
    through: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Transfer {
    id: u64,
    /// Else it stops.
    again: bool,
}

impl From<TakeBack> for Request {
    fn from(TakeBack { messages }: TakeBack) -> Self {
        Self::Messages(MessageAsk::TakeBack { messages })
    }
}

impl From<Again> for Request {
    fn from(Again { messages, text }: Again) -> Self {
        Self::Messages(MessageAsk::Again { messages, text })
    }
}

impl From<Tell> for Request {
    fn from(tell: Tell) -> Self {
        Self::Subagents(SubagentAsk::Tell {
            agent: tell.agent,
            subagent: tell.subagent,
            text: tell.text,
            through: tell.through,
        })
    }
}

impl From<Transfer> for Request {
    fn from(Transfer { id, again }: Transfer) -> Self {
        Self::Transfers(match again {
            true => TransferAsk::Again { id },
            false => TransferAsk::Cancel { id },
        })
    }
}

/// Reads a request of type `T`, and answers with what became of each message.
pub(crate) async fn write<T>(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError>
where
    T: serde::de::DeserializeOwned + Into<Request>,
{
    match daemon.ask(&parse::<T>(body)?.into()).await? {
        Reply::Sent { messages } => json(&messages),
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}
