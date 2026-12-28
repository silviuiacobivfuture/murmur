//! Serves local clients. Each is with one session at a time, and moves to
//! another one if it asks for it, or if its Claude instance is there.

use std::sync::{Arc, atomic::Ordering};

use murmur_client::{ClientError, Lines, Stream};
use murmur_proto::{Activity, Asked, Failure, Reply, Request, SessionInfo};
use tokio::sync::{OwnedSemaphorePermit, broadcast::error::RecvError};

use crate::{
    DaemonError, dialogs, fleet,
    guard::{self, Unlocked},
    handover::{Handed, next_request, wait, write},
    house::{House, Room, instance},
    hub::Hub,
    inbox::{self, Pile},
    requests::{After, handle},
    web,
};

/// What is known about the client.
pub(crate) struct By {
    /// It showed the pass of this machine's page.
    pub(crate) is_page: bool,
    /// See `Asked`.
    pub(crate) reads: u16,
}

pub(crate) struct Visitor {
    lines: Lines<Stream>,
    unlocked: Unlocked,
    /// It showed the pass of this machine's page, whichever session it is with
    /// now. What the Human accepts there counts for both sides of a role.
    is_page: bool,
    /// See `Asked`.
    reads: u16,
    /// It said which session it means.
    chose: bool,
    /// Its place among those served at once.
    _place: OwnedSemaphorePermit,
}

impl Visitor {
    pub(crate) fn new(stream: Stream, place: OwnedSemaphorePermit) -> Self {
        Self {
            lines: Lines::new(stream),
            unlocked: Unlocked::No,
            is_page: false,
            reads: 0,
            chose: false,
            _place: place,
        }
    }
}

/// Serves a client in a room, as one of the tasks that end with it. `request`
/// was read already, but is for this room.
pub(crate) fn attend(
    house: &Arc<House>,
    room: Arc<Room>,
    visitor: Visitor,
    request: Option<Request>,
) {
    let hub = room.hub.clone();
    hub.spawn(serve(house.clone(), room, visitor, request));
}

async fn serve(
    house: Arc<House>,
    room: Arc<Room>,
    mut visitor: Visitor,
    mut first: Option<Request>,
) {
    let hub = &room.hub;
    let mut handed = None;
    loop {
        let read = match first.take() {
            Some(request) => Ok(Some(request)),
            None => {
                let asked = next_request(&mut visitor.lines, handed.take()).await;
                asked.map(|asked| {
                    let Asked { reads, request } = asked?;
                    visitor.reads = reads;
                    Some(request)
                })
            }
        };
        let request = match read {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => {
                let _ = write(&mut visitor.lines, &Reply::Failed(error.failure())).await;
                return;
            }
        };
        match place_for(&house, &room, &visitor, &request) {
            Ok(None) => {}
            Ok(Some(other)) => {
                // What it has shown counts only for the session it was in.
                visitor.unlocked = Unlocked::No;
                if let Request::Select { .. } = request {
                    visitor.chose = true;
                    if write(&mut visitor.lines, &Reply::Done).await.is_ok() {
                        attend(&house, other, visitor, None);
                    }
                } else {
                    attend(&house, other, visitor, Some(request));
                }
                return;
            }
            Err(error) => {
                let reply = Reply::Failed(Failure::from(&error));
                if write(&mut visitor.lines, &reply).await.is_err() {
                    return;
                }
                continue;
            }
        }
        let lines = &mut visitor.lines;
        let done = match request {
            Request::Received => Ok(None),
            Request::Select { .. } => {
                visitor.chose = true;
                write(lines, &Reply::Done).await.map(|()| None)
            }
            Request::Subscribe => stream_activity(&house, hub, lines).await.map(|()| None),
            Request::Wait { claude_session } => wait(hub, lines, claude_session).await,
            Request::Launch { launcher } => {
                let waited = fleet::wait(hub, lines, launcher).await;
                waited.map(|()| None)
            }
            Request::OpenDialog {
                claude_session,
                key,
                ask,
            } => dialogs::open(&house, hub, lines, &claude_session, key, ask)
                .await
                .map(|()| None),
            Request::Unlock { pin } => {
                let page = web::room(&house);
                visitor.is_page |= page.hub.web.issued(&pin);
                let reply = match guard::unlock_client(hub, &page.hub, pin).await {
                    Ok(shown) => {
                        visitor.unlocked = shown;
                        Reply::Done
                    }
                    Err(error) => {
                        visitor.unlocked = Unlocked::No;
                        Reply::Failed(Failure::from(&error))
                    }
                };
                write(lines, &reply).await.map(|()| None)
            }
            request => {
                dialogs::end_with(hub, &request);
                let by = By {
                    is_page: visitor.is_page,
                    reads: visitor.reads,
                };
                let result = match guard::check(hub, &visitor.unlocked, &request) {
                    Ok(()) => handle(&house, &room, request, by).await,
                    Err(error) => Err(error),
                };
                let (reply, after) = match result {
                    Ok(answer) => answer,
                    Err(error) => (Reply::Failed(Failure::from(&error)), After::Nothing),
                };
                // Whoever comes after the answer must not end with this room.
                if matches!(after, After::Forget) {
                    hub.is_leaving.store(true, Ordering::Relaxed);
                }
                let written = write(lines, &reply).await;
                match act(&house, &room, after) {
                    Then::Stay(next) => written.map(|()| next),
                    Then::Move(other) => {
                        if written.is_ok() {
                            visitor.unlocked = Unlocked::No;
                            attend(&house, other, visitor, None);
                        }
                        return;
                    }
                }
            }
        };
        match done {
            Ok(next) => handed = next,
            Err(_) => return,
        }
    }
}

enum Then {
    Stay(Option<Handed>),
    Move(Arc<Room>),
}

/// Even if the client is gone, or the machine would have left the session
/// without forgetting it.
fn act(house: &Arc<House>, room: &Arc<Room>, after: After) -> Then {
    match after {
        After::Nothing => {}
        After::Handed(handed) => return Then::Stay(Some(handed)),
        After::Entered(other) if !Arc::ptr_eq(&other, room) => return Then::Move(other),
        After::Entered(_) => {}
        // Not as one of the room's own tasks, since those end with it.
        After::Forget => {
            let (house, room) = (house.clone(), room.clone());
            house.clone().spawn(async move {
                if let Err(error) = house.close_room(&room).await {
                    house.first().hub.problem(&error);
                }
            });
        }
        After::Reopen => house.reopen.notify_one(),
    }
    Then::Stay(None)
}

/// Where a request belongs, if not here.
fn place_for(
    house: &House,
    room: &Arc<Room>,
    visitor: &Visitor,
    request: &Request,
) -> Result<Option<Arc<Room>>, DaemonError> {
    let other = match request {
        Request::Select { session } => Some(house.find(session)?),
        request => instance(request).and_then(|session| house.room_with(session)),
    };
    let Some(other) = other.filter(|other| !Arc::ptr_eq(other, room)) else {
        return Ok(None);
    };
    match request {
        // It is to be in this session, and can be in only one.
        Request::EnableAgent { switch: true, .. } if visitor.chose => Ok(None),
        Request::EnableAgent { .. } if visitor.chose => {
            let (_, name) = other.hub.session().ok_or(DaemonError::NoSession)?;
            Err(DaemonError::AgentElsewhere(name))
        }
        _ => Ok(Some(other)),
    }
}

/// The sessions that are not shown, for example to see what waits there.
fn others(house: &House, hub: &Hub) -> (Vec<SessionInfo>, Vec<Pile>) {
    if house.rooms().len() < 2 {
        return Default::default();
    }
    let mut all = house.sessions(hub);
    all.retain(|session| !session.is_shown);
    (all, inbox::elsewhere(house, hub))
}

async fn stream_activity(
    house: &House,
    hub: &Hub,
    lines: &mut Lines<Stream>,
) -> Result<(), ClientError> {
    let mut activity = hub.activity.subscribe();
    let mut changes = hub.fleet.changes.subscribe();
    let mut known = others(house, hub);
    write(lines, &Reply::Done).await?;
    loop {
        let next = tokio::select! {
            next = activity.recv() => next,
            Ok(()) = changes.changed() => {
                let now = others(house, hub);
                if now == known {
                    continue;
                }
                known = now;
                Ok(Activity::StatusChanged)
            }
            // The client says nothing more, so this only ends when it leaves.
            _ = lines.read::<Request>() => return Err(ClientError::Disconnected),
        };
        match next {
            Ok(activity) => write(lines, &Reply::Activity(activity)).await?,
            // A slow client missed something, so it should look at everything.
            Err(RecvError::Lagged(_)) => {
                for all in [Activity::StatusChanged, Activity::HistoryChanged] {
                    write(lines, &Reply::Activity(all)).await?;
                }
            }
            Err(RecvError::Closed) => return Err(ClientError::Disconnected),
        }
    }
}
