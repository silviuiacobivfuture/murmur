//! The groups of requests that are new in 0.4.0, one path for each. The page
//! sends the `ask` of a group as JSON. It always speaks for the Human: a page
//! that could name an agent as the sender would get around who may do what.

use murmur_proto::{
    ArrangeAsk, ChangeAsk, PlaneAsk, Reply, Request, Sender, TaskAsk, TeamAsk, UpdateAsk,
};
use serde::de::DeserializeOwned;

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    owner::Owners,
    phones::Paired,
    respond::{Response, done, json},
};

/// The paths below `/api/asks/`.
pub(crate) const GROUPS: [&str; 6] = ["team", "change", "task", "plane", "arrange", "updates"];

fn read<T: DeserializeOwned>(body: &[u8], group: fn(T) -> Request) -> Result<Request, WebError> {
    let mut request = group(parse(body)?);
    match &mut request {
        Request::Team(TeamAsk::Change { from, .. } | TeamAsk::FromTemplate { from, .. })
        | Request::Change(ChangeAsk::Ask { from, .. })
        | Request::Task(TaskAsk::Act { from, .. }) => *from = Sender::User,
        _ => {}
    }
    Ok(request)
}

pub(crate) async fn handle(
    owners: &Owners,
    daemon: &Daemon,
    group: &str,
    body: &[u8],
    (paired, is_here): (&Paired, bool),
) -> Result<Response, WebError> {
    let request = match group {
        "team" => read(body, Request::Team),
        "change" => read::<ChangeAsk>(body, Request::Change),
        "task" => read::<TaskAsk>(body, Request::Task),
        "plane" => read::<PlaneAsk>(body, Request::Plane),
        "arrange" => read::<ArrangeAsk>(body, Request::Arrange),
        "updates" => read::<UpdateAsk>(body, Request::Updates),
        _ => Err(WebError::NotOffered),
    }?;
    if request.rule().manages {
        let status = daemon.status().await?;
        let checked = owners.check_managing(daemon, &status, paired, is_here);
        checked.await?;
    }
    match owners.ask(daemon, &request).await? {
        Reply::Done => Ok(done()),
        reply @ (Reply::ChangeWaits { .. }
        | Reply::Outcome(_)
        | Reply::Why(_)
        | Reply::Tasks(_)
        | Reply::Task(_)
        | Reply::PlaneCheck(_)
        | Reply::PlaneProjects { .. }
        | Reply::Templates { .. }
        | Reply::Claudes { .. }
        | Reply::Release { .. }) => json(&reply),
        _ => Err(unexpected()),
    }
}
