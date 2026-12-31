//! Roles, dialogs, the inbox, and what agents did. As everywhere, each request
//! has its own type, so the page can never pass on anything else.
//!
//! What the Human accepts here counts for both sides of a role. The daemon
//! believes that only of a connection that showed the page's pass, so those
//! that gave a PIN show it as well.

use std::time::Duration;

use murmur_core::Label;
use murmur_proto::{BlockAsk, DialogReply, EntryId, MachineAsk, Reply, Request, Role, WorkAsk};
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
pub(crate) struct AskRole {
    role: Role,
    to: Label,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AnswerRole {
    id: EntryId,
    allow: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct CancelRole {
    id: EntryId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetOrder {
    order: Vec<Label>,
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

impl From<AskRole> for Request {
    fn from(AskRole { role, to }: AskRole) -> Self {
        Self::AskRole { role, to }
    }
}

impl From<CancelRole> for Request {
    fn from(CancelRole { id }: CancelRole) -> Self {
        Self::CancelRole { id }
    }
}

impl From<SetOrder> for Request {
    fn from(SetOrder { order }: SetOrder) -> Self {
        Self::SetMainOrder { order }
    }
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

/// Needs the PIN to accept, if there is one, but not to refuse.
pub(crate) async fn answer_role(
    owners: &Owners,
    daemon: &Daemon,
    body: &[u8],
) -> Result<Response, WebError> {
    let AnswerRole { id, allow } = parse(body)?;
    let request = Request::AnswerRole { id, allow };
    let reply = match &daemon.open {
        Some(_) => owners.ask(daemon, &request).await?,
        // The page's pass would stand for the PIN.
        None if allow && daemon.status().await?.pin_set => return Err(WebError::Locked),
        None => daemon.ask(&request).await?,
    };
    match reply {
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}

/// Allowing a tool runs something, so it needs the PIN, if there is one. Answers
/// to questions are like messages, which a paired phone writes without it.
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
