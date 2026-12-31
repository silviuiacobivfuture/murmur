//! Serves local clients. Each is with one room at a time, and moves to
//! another one if it asks for it, or if its Claude instance is there.

use std::sync::{Arc, atomic::Ordering};

use murmur_client::{ClientError, Stream};
use murmur_proto::{Activity, Asked, Failure, Reply, Request, RoomInfo, Secret, StartAsk};
use tokio::sync::{OwnedSemaphorePermit, broadcast::error::RecvError};

use crate::{
    DaemonError, changes, contexts, control, dialogs,
    dispatch::instance,
    fleet,
    guard::{self, Unlocked},
    handover::{Handed, next_request, wait},
    house::{House, Room},
    hub::Hub,
    inbox::{self, Pile},
    lines::Lines,
    requests::{After, handle},
    upkeep, web,
};

/// What is known about the client.
pub(crate) struct By {
    /// It showed the pass of this machine's page.
    pub(crate) is_page: bool,
    /// It showed the PIN, or is the page. In a room without a PIN nobody can show
    /// that the Human asks, see `Author::Somebody`.
    pub(crate) is_proven: bool,
    /// It showed the PIN itself. The page alone is open to whoever holds the phone.
    pub(crate) gave_pin: bool,
    /// That PIN, to show it to another machine. See `human`.
    pub(crate) pin: Option<Secret>,
    /// See `Asked`.
    pub(crate) reads: u16,
}

pub(crate) struct Visitor {
    lines: Lines,
    unlocked: Unlocked,
    pin: Option<Secret>,
    /// It showed the pass of this machine's page, whichever room it is with
    /// now. What the Human accepts there counts for both sides of a role.
    is_page: bool,
    /// It said which room it means.
    chose: bool,
    /// Its place among those served at once.
    _place: OwnedSemaphorePermit,
}

impl Visitor {
    pub(crate) fn new(stream: Stream, place: OwnedSemaphorePermit) -> Self {
        Self {
            lines: Lines::new(stream),
            unlocked: Unlocked::No,
            pin: None,
            is_page: false,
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
                    visitor.lines.reads = reads;
                    Some(request)
                })
            }
        };
        let request = match read {
            Ok(Some(request)) => request,
            Ok(None) => return,
            Err(error) => {
                let _ = visitor.lines.write(&Reply::Failed(error.failure())).await;
                return;
            }
        };
        match place_for(&house, &room, &visitor, &request) {
            Ok(None) => {}
            Ok(Some(other)) => {
                // What it has shown counts only for the room it was in.
                visitor.unlocked = Unlocked::No;
                if let Request::Select { .. } = request {
                    visitor.chose = true;
                    if visitor.lines.write(&Reply::Done).await.is_ok() {
                        attend(&house, other, visitor, None);
                    }
                } else {
                    attend(&house, other, visitor, Some(request));
                }
                return;
            }
            Err(error) => {
                let reply = Reply::Failed(Failure::from(&error));
                if visitor.lines.write(&reply).await.is_err() {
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
                lines.write(&Reply::Done).await.map(|()| None)
            }
            Request::Subscribe => stream_activity(&house, hub, lines).await.map(|()| None),
            Request::Wait { claude_session } => wait(hub, lines, claude_session).await,
            Request::Launch { launcher } => {
                let waited = fleet::wait(hub, lines, launcher).await;
                waited.map(|()| None)
            }
            Request::Start(StartAsk::Desktop { terminal }) => {
                let served = hub.fleet.starts.desk.serve(lines, terminal).await;
                served.map(|()| None)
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
                let given = pin.clone();
                let reply = match guard::unlock_client(&house, hub, &page.hub, pin).await {
                    Ok(shown) => {
                        // The pass of the page is none.
                        let is_pin = matches!(shown, Unlocked::With(_));
                        visitor.pin = is_pin.then_some(given);
                        visitor.unlocked = shown;
                        Reply::Done
                    }
                    Err(error) => {
                        visitor.unlocked = Unlocked::No;
                        Reply::Failed(Failure::from(&error))
                    }
                };
                lines.write(&reply).await.map(|()| None)
            }
            request => {
                dialogs::end_with(hub, &request);
                let by = By {
                    is_page: visitor.is_page,
                    is_proven: guard::is_proven(hub, &visitor.unlocked),
                    gave_pin: guard::gave_pin(hub, &visitor.unlocked),
                    pin: visitor.pin.clone(),
                    reads: lines.reads,
                };
                let help = contexts::help::id_of(&request);
                let result = match guard::check(hub, &visitor.unlocked, &request) {
                    Ok(()) => {
                        let done = handle(&house, &room, request, by);
                        contexts::help::attended(hub, lines, help, done).await
                    }
                    Err(error) => Err(error),
                };
                let (reply, after) = match result {
                    Ok(answer) => answer,
                    Err(error) => (Reply::Failed(error.failure()), After::Nothing),
                };
                // Whoever comes after the answer must not end with this room.
                if matches!(after, After::Forget) {
                    hub.is_leaving.store(true, Ordering::Relaxed);
                }
                let written = lines.write(&reply).await;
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

/// Even if the client is gone, or the machine would have left the room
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
        After::Reconnect => upkeep::reconnect(house),
        After::Reopen => house.reopen.notify_one(),
        After::Try(net) => house.spawn(control::try_net(house.clone(), room.clone(), net)),
    }
    Then::Stay(None)
}

/// For another machine, whose answer is on its way.
pub(crate) fn carry_on(house: &Arc<House>, room: &Arc<Room>, after: After) {
    if !matches!(after, After::Forget) {
        act(house, room, after);
        return;
    }
    // The others hear of it and end their connections, so not before the answer.
    let (its, room) = (house.clone(), room.clone());
    house.spawn(async move {
        match changes::leave(&room.hub).await {
            Ok(()) => {
                room.hub.is_leaving.store(true, Ordering::Relaxed);
                act(&its, &room, After::Forget);
            }
            Err(error) => room.hub.problem(&error),
        }
    });
}

/// Where a request belongs, if not here.
fn place_for(
    house: &House,
    room: &Arc<Room>,
    visitor: &Visitor,
    request: &Request,
) -> Result<Option<Arc<Room>>, DaemonError> {
    let other = match request {
        Request::Select { room } => Some(house.find(room)?),
        request => instance(request).and_then(|session| house.room_with(session)),
    };
    let Some(other) = other.filter(|other| !Arc::ptr_eq(other, room)) else {
        return Ok(None);
    };
    match request {
        // It is to be in this room, and can be in only one.
        Request::EnableAgent { switch: true, .. } if visitor.chose => Ok(None),
        Request::EnableAgent { .. } if visitor.chose => {
            let (_, name) = other.hub.room().ok_or(DaemonError::NoRoom)?;
            Err(DaemonError::AgentElsewhere(name))
        }
        _ => Ok(Some(other)),
    }
}

/// The rooms that are not shown, for example to see what waits there.
fn others(house: &House, hub: &Hub) -> (Vec<RoomInfo>, Vec<Pile>) {
    if house.rooms().len() < 2 {
        return Default::default();
    }
    let mut all = house.room_infos(hub);
    all.retain(|room| !room.is_shown);
    (all, inbox::elsewhere(house, hub))
}

async fn stream_activity(house: &House, hub: &Hub, lines: &mut Lines) -> Result<(), ClientError> {
    let mut activity = hub.activity.subscribe();
    let mut changes = hub.fleet.changes.subscribe();
    let mut known = others(house, hub);
    lines.write(&Reply::Done).await?;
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
            Ok(activity) => lines.write(&Reply::Activity(activity)).await?,
            // A slow client missed something, so it should look at everything.
            Err(RecvError::Lagged(_)) => {
                for all in [Activity::StatusChanged, Activity::HistoryChanged] {
                    lines.write(&Reply::Activity(all)).await?;
                }
            }
            Err(RecvError::Closed) => return Err(ClientError::Disconnected),
        }
    }
}

impl DaemonError {
    /// As it is shown. What another daemon said stays as it was.
    pub(crate) fn failure(&self) -> Failure {
        match self {
            Self::Client(error) => error.failure(),
            error => Failure::from(error),
        }
    }
}
