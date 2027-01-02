//! What a signed-in phone may ask for at any time. Each request has its own type here, so the
//! page can never pass anything else on to the daemon.

use std::time::{Duration, SystemTime};

use murmur_client::ClientError;
use murmur_core::{Address, Label, Policy, Popups, Recipient};
use murmur_proto::{
    EntryId, Failure, Guide, NextLead, Refused, Reply, Request, RouteAsk, Scope, Sender, Status,
    Template,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    WebError,
    codes::unix_millis,
    daemon::{Daemon, unexpected},
    hub::{Hub, Problem},
    phones::Paired,
    respond::{Response, done, json},
    upload::{UploadId, Uploads},
};

/// The daemon copies the files before it answers.
const FILE_PATIENCE: Duration = Duration::from_secs(5 * 60);

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Decide {
    message: EntryId,
    allow: bool,
    #[serde(default)]
    note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPolicy {
    scope: Scope,
    policy: Option<Policy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Send {
    to: Recipient,
    text: String,
    reply_to: Option<EntryId>,
    #[serde(default)]
    files: Vec<UploadId>,
    /// Whether agents may write to each other about it without asking.
    #[serde(default)]
    together: bool,
}

/// For the router, which finds who gets it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Say {
    text: String,
    #[serde(default)]
    files: Vec<UploadId>,
}

/// Uploads for the shared clipboard, or to be deleted.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Files {
    files: Vec<UploadId>,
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
    /// If it leads: who does that next.
    next: Option<NextLead>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Lead {
    agent: Address,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Restart {
    agent: Address,
}

/// Only the newest signed release can be installed this way.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Update {
    machines: Vec<Label>,
}

/// Of the machine that serves the page.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetPopups {
    popups: Popups,
}

impl From<SetPopups> for Request {
    fn from(SetPopups { popups }: SetPopups) -> Self {
        Self::SetPopups { popups }
    }
}

/// The interrupted one of the machine that serves the page, on its clipboard.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Paste {
    resume: bool,
}

impl From<Paste> for Request {
    fn from(Paste { resume }: Paste) -> Self {
        if resume {
            Self::ContinuePaste
        } else {
            Self::ForgetPaste
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SetSending {
    fast: bool,
}

impl From<SetSending> for Request {
    fn from(SetSending { fast }: SetSending) -> Self {
        Self::SetFastSending { enabled: fast }
    }
}

impl From<Lead> for Request {
    fn from(Lead { agent }: Lead) -> Self {
        Self::SetLead { agent }
    }
}

impl From<Restart> for Request {
    fn from(Restart { agent }: Restart) -> Self {
        Self::RestartAgent { agent }
    }
}

impl From<Update> for Request {
    fn from(Update { machines }: Update) -> Self {
        Self::Update { machines }
    }
}

impl From<Rename> for Request {
    fn from(Rename { machine, name }: Rename) -> Self {
        Self::RenameMachine { machine, name }
    }
}

impl From<Dismiss> for Request {
    fn from(Dismiss { agent, next }: Dismiss) -> Self {
        Self::DismissAgent { agent, next }
    }
}

impl From<Decide> for Request {
    fn from(
        Decide {
            message,
            allow,
            note,
        }: Decide,
    ) -> Self {
        Self::Decide {
            message,
            allow,
            note,
        }
    }
}

impl From<SetPolicy> for Request {
    fn from(SetPolicy { scope, policy }: SetPolicy) -> Self {
        Self::SetPolicy { scope, policy }
    }
}

/// Reads a request of type `T` and forwards it.
pub(crate) async fn forward<T>(daemon: &Daemon, body: &[u8]) -> Result<Response, WebError>
where
    T: DeserializeOwned + Into<Request>,
{
    match daemon.ask(&parse::<T>(body)?.into()).await? {
        Reply::Done => Ok(done()),
        // It was asked for, and waits for the yes of the Human.
        reply @ Reply::ChangeWaits { .. } => json(&reply),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn send(
    daemon: &Daemon,
    uploads: &Uploads,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let send: Send = parse(body)?;
    let request = Request::Send {
        from: Sender::User,
        to: send.to,
        text: send.text,
        files: uploads.find(&send.files, paired)?,
        reply_to: send.reply_to,
        why: String::new(),
        next: String::new(),
        together: send.together,
    };
    match with_files(daemon, uploads, &request, &send.files).await? {
        Reply::Sent { messages } => json(&messages),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn say(
    daemon: &Daemon,
    uploads: &Uploads,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let say: Say = parse(body)?;
    let request = Request::Route(RouteAsk::Say {
        text: say.text,
        files: uploads.find(&say.files, paired)?,
        reply_to: None,
    });
    match with_files(daemon, uploads, &request, &say.files).await? {
        Reply::Sent { messages } => json(&messages),
        _ => Err(unexpected()),
    }
}

pub(crate) async fn share(
    daemon: &Daemon,
    uploads: &Uploads,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let share: Files = parse(body)?;
    let files = uploads.find(&share.files, paired)?;
    let request = Request::CopyFiles { files };
    match with_files(daemon, uploads, &request, &share.files).await? {
        Reply::Done => Ok(done()),
        _ => Err(unexpected()),
    }
}

/// The bytes of a file that the Human chose.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateFile {
    bytes: Vec<u8>,
}

/// What a template from a file has in it, or why it is none. Nothing is kept: that is a
/// request of its own, after the Human saw this.
pub(crate) fn template(body: &[u8]) -> Result<Response, WebError> {
    let TemplateFile { bytes } = parse(body)?;
    let template = Template::from_file(&bytes);
    let refused = |error: Refused| ClientError::Refused(Failure::from(&error));
    let template = template.map_err(refused)?;
    let parts = template.parts();
    json(&serde_json::json!({ "template": template, "parts": parts }))
}

pub(crate) fn discard(
    uploads: &Uploads,
    body: &[u8],
    paired: &Paired,
) -> Result<Response, WebError> {
    let Files { files } = parse(body)?;
    uploads.find(&files, paired)?;
    uploads.finish(&files);
    Ok(done())
}

/// Deletes the uploads only if the daemon took them, so that a refused request
/// can be repeated.
pub(crate) async fn with_files(
    daemon: &Daemon,
    uploads: &Uploads,
    request: &Request,
    files: &[UploadId],
) -> Result<Reply, WebError> {
    let reply = match files {
        [] => daemon.ask(request).await?,
        _ => daemon.ask_within(request, FILE_PATIENCE).await?,
    };
    uploads.finish(files);
    Ok(reply)
}

/// The error of serde repeats what was sent, which can be a password in the wrong
/// place. So only the place is told.
pub(crate) fn parse<T: DeserializeOwned>(body: &[u8]) -> Result<T, WebError> {
    serde_json::from_slice(body).map_err(|error| {
        let (line, column) = (error.line(), error.column());
        WebError::Invalid(format!(
            "it is not what the page may send, at line {line}, column {column}"
        ))
    })
}

#[derive(Serialize)]
struct Overview {
    /// Lets the page show correct durations when the phone's clock is wrong.
    now: u64,
    status: Status,
    /// What the room still needs, in the words of the window and the terminal.
    guide: Option<ShownGuide>,
    problems: Vec<Problem>,
    /// The name of the phone that asks.
    phone: Label,
    /// Whether it gave the PIN lately.
    unlocked: bool,
    /// Whether it is a browser on this machine itself, see `check_managing`.
    here: bool,
}

#[derive(Serialize)]
struct ShownGuide {
    #[serde(flatten)]
    guide: Guide,
    on_home: bool,
    progress: String,
}

impl ShownGuide {
    fn of(status: &Status) -> Option<Self> {
        let guide = Guide::of(status)?;
        Some(Self {
            on_home: guide.is_on_home(),
            progress: guide.progress(),
            guide,
        })
    }
}

pub(crate) async fn status(
    daemon: &Daemon,
    hub: &Hub,
    paired: &Paired,
    here: bool,
) -> Result<Response, WebError> {
    let status = daemon.status().await?;
    json(&Overview {
        now: unix_millis(SystemTime::now()),
        guide: ShownGuide::of(&status),
        status,
        problems: hub.problems(),
        phone: paired.name.clone(),
        unlocked: daemon.open.is_some(),
        here,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn what_was_sent_wrongly_is_not_repeated() {
        for body in [r#"{"fast":"hunter2"}"#, r#"{"hunter2":true}"#] {
            let error = parse::<SetSending>(body.as_bytes()).err().unwrap();
            assert!(!format!("{error:?}").contains("hunter2"), "{error:?}");
        }
    }
}
