//! The session that has the page of this machine. The page and its phones show all
//! sessions, and the PIN of this one protects them.
//!
//! Anybody at the computer can enter another session, and somebody else can have
//! chosen everything in there. So this machine notes which session has the page.
//! With a PIN it keeps it until the page is turned off with that PIN.

use std::sync::{Arc, Mutex};

use super::has_pin;
use crate::{
    DaemonError,
    house::{House, Room},
    hub::{Hub, lock},
    profile::PAGE,
    shared,
};

/// In the session itself, so that it ends with it: whether it has the page.
const HAS_PAGE: &str = "has_page";

/// The session that was noted, by its ID.
#[derive(Default)]
pub(crate) struct Kept(Mutex<Option<[u8; 16]>>);

impl Kept {
    /// Reads what was noted before the daemon started. If a change was cut short,
    /// the last one counts.
    pub(crate) fn restore(&self, house: &House) {
        let noted = house.rooms().into_iter().filter_map(|room| {
            let read = room.hub.with(|active| {
                let noted = shared::load::<bool>(&active.engine, HAS_PAGE)?;
                Ok::<_, DaemonError>((noted, active.enrolment.session))
            });
            let (noted, session) = read.ok()?;
            let (at, is_here) = noted?;
            is_here.then_some((at, session))
        });
        *lock(&self.0) = noted.max().map(|(_, session)| session);
    }
}

struct Candidate {
    room: Arc<Room>,
    session: [u8; 16],
    is_foreign: bool,
    /// Who serves the page was chosen there.
    is_chosen: bool,
    /// Also if that cannot be read.
    has_pin: bool,
}

/// The session with the page: the noted one, if it has a PIN. Otherwise one in
/// which the Human chose the main machine, and all machines take the same one of
/// several. One with a PIN that is not noted does not count then: the Human may not
/// even know it. Without any it is the first that there is.
pub(crate) fn room(house: &House) -> Arc<Room> {
    let kept = *lock(&house.page.0);
    let candidates = house.rooms().into_iter().filter_map(|room| {
        let found = room.hub.with(|active| {
            let engine = &active.engine;
            Ok::<_, DaemonError>((
                active.enrolment.session,
                engine.is_foreign_session(),
                engine.main_chosen().is_some(),
                engine.is_member(engine.id()),
            ))
        });
        let (session, is_foreign, is_chosen, is_member) = found.ok()?;
        let has_pin = has_pin(&room.hub).unwrap_or(true);
        is_member.then_some(Candidate {
            room,
            session,
            is_foreign,
            is_chosen,
            has_pin,
        })
    });
    let candidates: Vec<_> = candidates.collect();
    let is_kept = |one: &&Candidate| Some(one.session) == kept;
    let noted = candidates.iter().find(is_kept);
    if let Some(noted) = noted.filter(|noted| noted.has_pin) {
        return noted.room.clone();
    }
    let may_have = |one: &&Candidate| one.is_chosen && (noted.is_none() || !one.has_pin);
    let chosen = candidates.iter().filter(may_have);
    let first = chosen.min_by_key(|one| (one.is_foreign, one.session));
    first.map_or_else(|| house.usual(), |one| one.room.clone())
}

/// Notes the session that has the page, once there is something to keep: a choice,
/// a page or a phone.
pub(crate) fn note(house: &House, room: &Room) -> Result<(), DaemonError> {
    let hub = &room.hub;
    let is_chosen = hub.with(|active| Ok::<_, DaemonError>(active.engine.main_chosen().is_some()));
    let has_page = is_chosen?
        || !hub.web.phones().is_empty()
        || room.is_first && matches!(hub.profile.load(PAGE), Ok(Some(true)));
    match has_page {
        true => claim(house, hub),
        false => Ok(()),
    }
}

/// Notes that this session has the page from now on, and no other one.
pub(crate) fn claim(house: &House, hub: &Hub) -> Result<(), DaemonError> {
    let Some((session, _)) = hub.session() else {
        return Ok(());
    };
    let before = *lock(&house.page.0);
    if before == Some(session) {
        return Ok(());
    }
    let keep = |hub: &Hub, is_here: bool| {
        hub.with(|active| shared::save_here(&active.engine, HAS_PAGE, &is_here))
    };
    keep(hub, true)?;
    *lock(&house.page.0) = Some(session);
    for other in house.rooms() {
        if before.is_some() && other.hub.session().map(|(id, _)| id) == before {
            keep(&other.hub, false)?;
        }
    }
    Ok(())
}

/// The hub of that session, if whoever is in the session of `hub` may change
/// the page.
pub(crate) fn home(house: &House, hub: &Hub) -> Result<Arc<Hub>, DaemonError> {
    if !hub.has_session() {
        return Err(DaemonError::NoSession);
    }
    let home = room(house).hub.clone();
    if !std::ptr::eq(Arc::as_ptr(&home), hub) && home.has_session() && has_pin(&home)? {
        let (_, name) = home.session().ok_or(DaemonError::NoSession)?;
        return Err(DaemonError::PageElsewhere(name));
    }
    Ok(home)
}
