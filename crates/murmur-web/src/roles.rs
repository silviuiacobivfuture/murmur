//! Starting a lead, dialogs, the inbox, and what agents did. As everywhere, each request
//! has its own type, so the page can never pass on anything else.

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{BlockAsk, DialogReply, EntryId, MachineAsk, Reply, Request, WorkAsk};
use serde::Deserialize;

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    owner::Owners,
    respond::{Response, done, json},
};

/// The daemon may wait for news of an agent, and then for its machine.
const WORK_PATIENCE: Duration = Duration::from_secs(40);

/// A Claude session of this machine, as `ArrangeAsk::FindClaudes` lists it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddClaude {
    claude_session: String,
    title: Option<String>,
    folder: std::path::PathBuf,
    /// Out of the room that it is in.
    switch: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Start {
    machine: Label,
    folder: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Wait {}

/// Of the machine that serves the page.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AllowStart {
    allowed: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerDialog {
    dialog: EntryId,
    reply: DialogReply,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct MarkRead {
    answers: Vec<EntryId>,
}

impl From<AddClaude> for Request {
    fn from(add: AddClaude) -> Self {
        Self::EnableAgent {
            claude_session: add.claude_session,
            name: None,
            title: add.title,
            folder: add.folder,
            switch: add.switch,
        }
    }
}

impl From<Start> for Request {
    fn from(Start { machine, folder }: Start) -> Self {
        Self::StartLead { machine, folder }
    }
}

impl From<Wait> for Request {
    fn from(Wait {}: Wait) -> Self {
        Self::WaitForLead
    }
}

impl From<AllowStart> for Request {
    fn from(AllowStart { allowed }: AllowStart) -> Self {
        Self::AllowStart { allowed }
    }
}

impl From<MarkRead> for Request {
    fn from(MarkRead { answers }: MarkRead) -> Self {
        Self::MarkRead { answers }
    }
}

/// Allowing a tool runs something, so it needs the PIN, if there is one. Answers
/// to questions are like messages, which a signed-in phone writes without it.
pub(crate) async fn answer_dialog(
    owners: &Owners,
    daemon: &Daemon,
    body: &[u8],
) -> Result<Response, WebError> {
    let AnswerDialog { dialog, reply } = parse(body)?;
    let allows = reply == DialogReply::Allow(true);
    let request = Request::AnswerDialog { dialog, reply };
    let reply = match &daemon.open {
        Some(_) if allows => owners.ask(daemon, &request).await?,
        None if allows && daemon.status().await?.pin_set => return Err(WebError::Locked),
        _ => daemon.ask(&request).await?,
    };
    match reply {
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn inbox(daemon: &Daemon) -> Result<Response, WebError> {
    match daemon.ask(&Request::Inbox).await? {
        reply @ Reply::Inbox { .. } => json(&reply),
        _ => Err(unexpected()),
    }
}

/// It can hold secrets, so the page's pass does not stand for the PIN.
async fn needs_pin(daemon: &Daemon) -> Result<(), WebError> {
    match daemon.open.is_none() && daemon.status().await?.pin_set {
        true => Err(WebError::Locked),
        false => Ok(()),
    }
}

pub(crate) async fn work(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    needs_pin(daemon).await?;
    let request = Request::Work(parse::<WorkAsk>(body)?);
    match daemon.ask_within(&request, WORK_PATIENCE).await? {
        Reply::Work(page) => json(&page),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn block(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    needs_pin(daemon).await?;
    let request = Request::Block(parse::<BlockAsk>(body)?);
    match daemon.ask_within(&request, WORK_PATIENCE).await? {
        Reply::Block(text) => json(&text),
        _ => Err(unexpected()),
    }
}

/// What a machine is, how busy it is, and what fills its disks.
pub(crate) async fn machine(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError> {
    needs_pin(daemon).await?;
    let request = Request::Machine(parse::<MachineAsk>(body)?);
    match daemon.ask_within(&request, WORK_PATIENCE).await? {
        Reply::Machine(reply) => json(&reply),
        _ => Err(unexpected()),
    }
}
