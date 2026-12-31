//! The groups of requests, one path for each. The page sends the `ask` of a
//! group as JSON. It always speaks for the Human: a page that could name an agent as
//! the sender would get around who may do what.

use murmur_proto::{
    ArrangeAsk, ChangeAsk, DefaultsAsk, PlaneAsk, Reply, Request, RoomAsk, RouteAsk, Sender,
    TaskAsk, UpdateAsk,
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
pub(crate) const GROUPS: [&str; 8] = [
    "room", "change", "task", "plane", "arrange", "updates", "defaults", "route",
];

fn read<T: DeserializeOwned>(body: &[u8], group: fn(T) -> Request) -> Result<Request, WebError> {
    let mut request = group(parse(body)?);
    match &mut request {
        Request::Room(RoomAsk::Change { from, .. } | RoomAsk::UseTemplate { from, .. })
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
        "room" => read::<RoomAsk>(body, Request::Room),
        "change" => read::<ChangeAsk>(body, Request::Change),
        "task" => read::<TaskAsk>(body, Request::Task),
        "plane" => read::<PlaneAsk>(body, Request::Plane),
        "arrange" => read::<ArrangeAsk>(body, Request::Arrange),
        "updates" => read::<UpdateAsk>(body, Request::Updates),
        "defaults" => read::<DefaultsAsk>(body, Request::Defaults),
        "route" => read::<RouteAsk>(body, Request::Route),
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
        | Reply::Defaults { .. }
        | Reply::Release { .. }
        | Reply::Routed(_)
        | Reply::Router { .. }) => json(&reply),
        _ => Err(unexpected()),
    }
}
