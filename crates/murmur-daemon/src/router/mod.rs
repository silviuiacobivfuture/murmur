//! The router: one agent of the Human that is in no room. It leads the group of their
//! machines, see `own`, so `start` chooses it and replaces it exactly as a lead.
//!
//! It can only look at who is there and hand a message of the Human on. `hand` does that:
//! murmur copies the words itself, so nothing that an agent wrote can pass for them.
//! `targets` collects who can get one, `told` is what screens and the router itself hear,
//! and `claude` is what its Claude is started with.

mod claude;
mod hand;
mod quick;
mod targets;
mod told;

use std::sync::{Arc, Mutex};

use murmur_core::Recipient;
use murmur_engine::{Draft, Engine};
use murmur_proto::{
    Activity, Area, DriveAsk, EntryId, HandedOn, Item, Reply, Request, RouteAsk, RouterInfo,
    RouterState, Sender,
};
use tokio::{sync::Mutex as AsyncMutex, task::block_in_place};

pub(crate) use self::{
    claude::{BEGIN, NAME, options, tune, write},
    hand::{bring, take_back},
    quick::{found, went},
    targets::here as targets_here,
    told::{handover, news, run},
};
use crate::{
    DaemonError, OwnError, RoleError, RouteError, files, guard,
    house::{House, Room},
    hub::{Active, Hub, lock, now},
    human, own, route, start,
};

/// In `Fleet`.
#[derive(Default)]
pub(crate) struct State {
    info: Mutex<RouterInfo>,
    /// Held while a message is handed on, so that none goes out twice.
    handing: AsyncMutex<()>,
    found: quick::Found,
}

impl House {
    /// The group of the Human's machines, which the router leads.
    pub(crate) fn group(&self) -> Option<Arc<Room>> {
        let place = self.own.places().into_iter().next();
        place.filter(|place| place.hub.is_in_room())
    }

    /// Wherever an agent can be.
    pub(crate) fn rooms_and_group(&self) -> Vec<Arc<Room>> {
        self.rooms().into_iter().chain(self.group()).collect()
    }
}

pub(crate) fn info(hub: &Hub) -> RouterInfo {
    let mut info = lock(&hub.fleet.router.info).clone();
    info.is_group = own::is_group(hub);
    info
}

/// Whether murmur may start a Claude here for this room. The yes is given for a room. The
/// router belongs to none, so a yes for any of them is enough: the Human turned it on.
pub(crate) fn may_start(starts: &start::State, engine: &Engine) -> Result<bool, DaemonError> {
    match engine.has_router() {
        true => Ok(*lock(&starts.for_router)),
        false => human::is_open(engine, Area::Starts),
    }
}

/// As `may_start`, with what is missing.
pub(crate) fn require_start(hub: &Hub) -> Result<(), DaemonError> {
    let has_router = hub.with(|active| Ok::<_, DaemonError>(active.engine.has_router()))?;
    if !has_router {
        human::require(hub, Area::Starts)?;
        return hub.with(|active| start::require_pin(&active.engine));
    }
    if *lock(&hub.fleet.starts.for_router) {
        return Ok(());
    }
    let name = hub.machine_name(hub.key.id()).ok_or(DaemonError::NoRoom)?;
    Err(RoleError::StartNotAllowed(name).into())
}

/// Looks whether the Human allowed it. Before any hub is held.
pub(crate) fn note_start(house: &House) {
    let is_open = |room: &Arc<Room>| {
        let open = room.hub.with(|active| {
            let engine = &active.engine;
            let has_pin = guard::stored_pin(engine)?.1.is_some();
            Ok::<_, DaemonError>(has_pin && human::is_open(engine, Area::Starts)?)
        });
        open.unwrap_or(false)
    };
    let may_start = house.rooms().iter().any(is_open);
    *lock(&house.first().hub.fleet.starts.for_router) = may_start;
}

/// What the hooks and the tools of the router ask for. It gets nothing else, whatever
/// its Claude was talked into: it cannot approve, change, send or give out work.
pub(crate) fn check(hub: &Hub, request: &Request) -> Result<(), DaemonError> {
    let is_its = matches!(
        request,
        Request::Status
            | Request::Received
            | Request::Select { .. }
            | Request::Subscribe
            | Request::FindAgent { .. }
            | Request::AgentOffline { .. }
            | Request::Turn { .. }
            | Request::Subagent { .. }
            | Request::Launched { .. }
            | Request::Receive { .. }
            | Request::Wait { .. }
            | Request::Handover { .. }
            | Request::DialogDone { .. }
            | Request::Transcript { .. }
            | Request::Title(_)
            // Its plugin gets the model of the Human this way. Commands never come.
            | Request::Drive(DriveAsk::Listen { .. } | DriveAsk::Tell { .. })
            | Request::Route(RouteAsk::Places { .. } | RouteAsk::HandOn { .. })
    );
    match is_its || !own::is_group(hub) {
        true => Ok(()),
        false => Err(RouteError::NotForRouter.into()),
    }
}

/// What the router answered or asked back and the Human did not read.
pub(crate) fn unread(house: &House) -> Vec<Item> {
    let group = house.group();
    let unread = group.map(|group| {
        let read =
            |active: &mut Active| Ok::<_, DaemonError>(active.engine.unread_of_router(now()));
        group.hub.with(read).unwrap_or_default()
    });
    unread.unwrap_or_default()
}

/// Notes that the Human read these, if they are of the router. Returns whether any was new.
pub(crate) fn mark(house: &House, answers: &[EntryId]) -> Result<bool, DaemonError> {
    let Some(group) = house.group() else {
        return Ok(false);
    };
    let mark = |active: &mut Active| active.engine.mark_read(answers, now());
    let is_new = group.hub.with(mark)?;
    if is_new {
        // In `Facts::read`. Screens only follow rooms.
        group.hub.changed();
        house.tell_all(&Activity::HistoryChanged);
    }
    Ok(is_new)
}

/// Only the router itself says something about a message of the Human.
pub(crate) fn why_of(from: &Sender, why: String) -> String {
    match from {
        Sender::User => String::new(),
        Sender::Agent(_) => why,
    }
}

fn group(house: &House) -> Result<Arc<Room>, DaemonError> {
    Ok(house.group().ok_or(OwnError::NoPassword)?)
}

fn shown(house: &House) -> Result<Reply, DaemonError> {
    let (always_ask, tune) = route::settings(house)?;
    Ok(Reply::Router {
        always_ask,
        tune,
        router: lock(&house.first().hub.fleet.router.info).clone(),
    })
}

pub(crate) async fn handle(
    house: &House,
    ask: RouteAsk,
    is_agent: bool,
) -> Result<Reply, DaemonError> {
    match ask {
        // What the Human and the router write, and all rooms, are not for other agents.
        RouteAsk::Chat { .. }
        | RouteAsk::Places {
            claude_session: None,
        } if is_agent => Err(RouteError::OnlyHuman.into()),
        RouteAsk::Turn { on } => turn(house, on),
        RouteAsk::Say {
            text,
            files,
            reply_to,
        } => say(house, text, &files, reply_to),
        RouteAsk::Chat { before, limit } => {
            let Some(group) = house.group() else {
                return Ok(Reply::Items { items: Vec::new() });
            };
            let limit = usize::from(limit.min(MAX_CHAT));
            let items = group
                .hub
                .with(|active| active.engine.router_chat(before, limit))?;
            Ok(Reply::Items { items })
        }
        RouteAsk::Places { claude_session } => {
            if let Some(session) = claude_session {
                group(house)?.hub.with(|active| {
                    hand::require_router(&mut active.engine, &session).map_err(DaemonError::from)
                })?;
            }
            Ok(Reply::RouteTargets {
                targets: targets::all(house).await,
            })
        }
        RouteAsk::HandOn {
            claude_session,
            message,
            room,
            to,
            note,
        } => {
            let asked = murmur_proto::HandOn {
                message,
                room,
                to,
                note,
                by_human: false,
            };
            let handed = hand::by_router(house, &claude_session, asked).await?;
            Ok(Reply::Handed(HandedOn {
                handed,
                taken_back: false,
                kept_by: None,
            }))
        }
        RouteAsk::Elsewhere { message, room, to } => {
            let handed = hand::elsewhere(house, message, room, to).await?;
            Ok(Reply::Handed(handed))
        }
        // `route` answers them.
        RouteAsk::Find { .. } | RouteAsk::Show | RouteAsk::Set { .. } | RouteAsk::Tune { .. } => {
            Err(murmur_engine::EngineError::Internal.into())
        }
    }
}

const MAX_CHAT: u16 = 500;

fn turn(house: &House, on: bool) -> Result<Reply, DaemonError> {
    let group = group(house)?;
    note_start(house);
    let is_here = lock(&group.hub.fleet.router.info).is_here();
    // One that runs goes on.
    if !(on && is_here) {
        group.hub.update(|engine| engine.turn_router(on, now()))?;
    }
    told::refresh(house);
    shown(house)
}

fn say(
    house: &House,
    text: String,
    files: &[std::path::PathBuf],
    reply_to: Option<murmur_proto::EntryId>,
) -> Result<Reply, DaemonError> {
    if text.trim().is_empty() && files.is_empty() {
        return Err(RouteError::Empty.into());
    }
    let group = group(house)?;
    let hub = &group.hub;
    let info = lock(&hub.fleet.router.info).clone();
    let router = info
        .agent
        .filter(|_| info.state == RouterState::Here)
        .ok_or(RouteError::Away)?;
    let attachments = files::import(&*hub.blobs()?, files)?;
    let draft = Draft {
        text,
        attachments,
        reply_to,
        ..Draft::default()
    };
    let to = Recipient::Agent(router);
    let messages = hub.update(|engine| engine.send(Sender::User, &to, draft, now()))?;
    house.tell_all(&Activity::HistoryChanged);
    Ok(Reply::Sent { messages })
}

/// The Human wrote and no router could take it, so the quick way did. One starts for what
/// comes next. An agent that asks who gets a message starts nothing.
pub(crate) fn need(house: &House, is_agent: bool) {
    let Some(group) = house.group().filter(|_| !is_agent) else {
        return;
    };
    if lock(&group.hub.fleet.router.info).is_here() {
        return;
    }
    let needed = block_in_place(|| group.hub.update(|engine| engine.need_router(now())));
    if let Err(error) = needed {
        group.hub.problem(&error);
    }
    group.hub.changed();
}
