//! What waits for the Human, in all rooms of this machine.
//!
//! It shows of each room what `status` and `history` show of it to anybody on
//! this machine, so no PIN is needed. To answer, a client goes to that room
//! and gives the PIN of that one, as `guard` demands.

use std::sync::{Arc, Mutex};

use murmur_core::{Label, MachineId};
use murmur_engine::{Engine, EngineError};
use murmur_proto::{
    EntryId, Event, INBOX_ITEMS, InboxItem, Item, Leading, MachineVersion, ROUTER, Reply, RoomInfo,
    Waiting,
};

use crate::{
    DaemonError, around, changes,
    clients::By,
    contexts,
    house::{House, hex},
    hub::{Active, Hub, is_removed, lock, now},
    limits, news, router, start, tasks, versions,
};

/// The rest of an answer is in the history. What the Human decides about is
/// never cut.
const MAX_ANSWER: usize = 4 * 1024;
/// A list ends early at this size. Nobody could look at more, and a client reads
/// no more than 64 MiB.
const MAX_BYTES: usize = 8 * 1024 * 1024;

/// From this `READS` on, a client knows answers that are in no room.
const READS_ROUTER: u16 = 7;

/// Something that waits, and since when.
type Since = (u64, Waiting);
/// What waits in one room, and the answers there that were not read.
pub(crate) type Pile = (Vec<Since>, Vec<EntryId>);

/// Everything in the inbox but answers.
pub(crate) fn open(house: &House, hub: &Hub, active: &Active) -> Vec<Since> {
    let engine = &active.engine;
    // Nobody can answer there any more.
    if is_removed(engine) {
        return Vec::new();
    }
    let items = |items: Vec<Item>, what: fn(Item) -> Waiting| {
        let since = move |item: Item| (item.timestamp.millis, what(item));
        items.into_iter().map(since)
    };
    let mut open: Vec<_> = items(engine.approvals(), |item| Waiting::Approval { item })
        .chain(items(engine.questions(), |item| Waiting::Question { item }))
        .chain(items(engine.dialogs(), |item| Waiting::Dialog { item }))
        .chain(tasks::waiting(hub, active))
        .chain(limits::waiting(hub, active))
        .chain(contexts::waiting(engine))
        .chain(wishes(engine))
        .chain(around::answers(house, &active.enrolment.room))
        // murmur looks after the lead. The Human hears of it only if it cannot.
        .chain(
            start::lead_asks(hub, engine)
                .and_then(|_| leaderless(start::leading(house, hub, active))),
        )
        .chain(updates(hub, engine))
        .collect();
    // One room with damage must not hide the others.
    let changes = changes::list(hub, engine).unwrap_or_default().into_iter();
    open.extend(changes.map(|change| (change.at, Waiting::Change { change })));
    open.sort_by_key(|(since, _)| *since);
    open
}

/// What other people ask for.
fn wishes(engine: &Engine) -> impl Iterator<Item = Since> {
    let all = engine.wishes_waiting(now()).into_iter();
    let knocks = engine.knocks_waiting(now()).into_iter();
    all.map(|wish| (wish.at, Waiting::Wish { wish }))
        .chain(knocks.map(|knock| (knock.at, Waiting::Knock { knock })))
}

/// One entry about the versions of all machines, before everything else, since
/// other things wait for it. While it asks to update this Human's machines, there
/// is no other question about a new version, and none while one is installed.
fn updates(hub: &Hub, engine: &Engine) -> Vec<Since> {
    let versions = versions::table(hub, engine);
    let is_behind = |one: &MachineVersion| one.human.is_none() && !one.is_newest;
    let asks_already = versions
        .as_ref()
        .is_some_and(|versions| !versions.later && versions.machines.iter().any(is_behind));
    let mut found = Vec::new();
    if !asks_already && !news::is_running(hub, engine) {
        let notice = news::notice(hub, engine);
        let open = notice.filter(|notice| notice.answer.is_none());
        found.extend(open.map(|notice| (0, Waiting::Update { notice })));
    }
    if let Some(versions) = versions {
        let since = if versions.later { u64::MAX } else { 0 };
        found.push((since, Waiting::Versions { versions }));
    }
    found
}

/// Between people, and nothing for agents.
fn is_private(what: &Waiting) -> bool {
    matches!(
        what,
        Waiting::Wish { .. } | Waiting::Knock { .. } | Waiting::NetAnswer { .. }
    )
}

/// Whether the Human still has to do something about it.
fn is_pressing(what: &Waiting) -> bool {
    match what {
        Waiting::Versions { versions } => !versions.later && !versions.running,
        _ => true,
    }
}

/// The same machines are often in several rooms, and are updated only once.
fn is_repeated(what: &Waiting, before: &[(u64, InboxItem)]) -> bool {
    let row = |machine: &MachineVersion| (machine.machine.clone(), machine.version.clone());
    before.iter().any(|(_, known)| match (what, &known.what) {
        (Waiting::Update { notice }, Waiting::Update { notice: known }) => {
            notice.release.version == known.release.version
        }
        (Waiting::Versions { versions }, Waiting::Versions { versions: known }) => {
            let known: Vec<_> = known.machines.iter().map(row).collect();
            versions
                .machines
                .iter()
                .all(|one| known.contains(&row(one)))
        }
        _ => false,
    })
}

fn leaderless(leading: Leading) -> Option<Since> {
    match leading {
        Leading::Away {
            agent,
            since,
            removed,
            ..
        } => Some((
            since,
            Waiting::Leaderless {
                agent,
                since,
                removed,
            },
        )),
        // Somebody leads, or the Human has decided already.
        Leading::None | Leading::Here | Leading::Waiting { .. } | Leading::Starting { .. } => None,
    }
}

/// How much waits in one room: everything in the inbox but answers that were
/// not read.
pub(crate) fn waiting(house: &House, hub: &Hub, active: &Active) -> usize {
    let open = open(house, hub, active);
    open.iter().filter(|(_, what)| is_pressing(what)).count()
}

/// The rooms that are not shown, and what waits there.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Others(Vec<RoomInfo>, Vec<Pile>);

/// As it was after so many changes in all rooms.
pub(crate) type Seen = Mutex<Option<(u64, Arc<Others>)>>;

/// To notice when something changes in another room. All who look at the same room share
/// one answer, since each change makes all of them ask.
pub(crate) fn others(house: &House, hub: &Hub) -> Arc<Others> {
    if house.rooms().len() < 2 {
        return Arc::default();
    }
    // The others wait here until the first one has it.
    let mut seen = lock(&hub.others);
    // Before the look, so that a change meanwhile is not missed.
    let count = *hub.fleet.changes.borrow();
    if let Some((_, known)) = seen.as_ref().filter(|(at, _)| *at == count) {
        return known.clone();
    }
    let mut rooms = house.room_infos(hub);
    rooms.retain(|room| !room.is_shown);
    let now = Arc::new(Others(rooms, elsewhere(house, hub)));
    *seen = Some((count, now.clone()));
    now
}

fn elsewhere(house: &House, hub: &Hub) -> Vec<Pile> {
    let mut rooms = house.rooms();
    rooms.retain(|room| !std::ptr::eq(&*room.hub, hub));
    let pile = |hub: &Hub| {
        let pile = |active: &mut Active| {
            let unread = active.engine.unread(now());
            Ok::<_, DaemonError>((open(house, hub, active), unread))
        };
        hub.with(pile).unwrap_or_default()
    };
    rooms.iter().map(|room| pile(&room.hub)).collect()
}

/// Answers `Request::Inbox`: what blocks an agent first, then answers that were
/// not read, each oldest first, and at most `INBOX_ITEMS`.
/// `By::reads` is what the client knows, see `Asked`. What people ask each other is not for
/// agents, and a program that did not show who it is learns only that it waits.
pub(crate) fn list(house: &House, by: &By) -> Result<Reply, DaemonError> {
    let (mut blocking, mut answers) = (Vec::new(), Vec::new());
    for room in house.rooms() {
        let hub = &room.hub;
        // Fails for the empty place of the first room, where nothing waits.
        let _ = hub.with(|active| {
            let room = hex(&active.enrolment.room);
            let name = active.room_name();
            let place = |(since, what)| {
                let item = InboxItem {
                    room: room.clone(),
                    room_name: name.clone(),
                    what,
                };
                (since, item)
            };
            let mut open = open(house, hub, active);
            open.retain(|(_, what)| {
                let is_private = is_private(what);
                what.is_known_to(by.reads)
                    && !(is_private && by.is_agent)
                    && !is_repeated(what, &blocking)
            });
            if !(by.is_page || by.is_in || by.gave_pin) {
                for (_, what) in &mut open {
                    match what {
                        Waiting::Wish { wish } => wish.why.clear(),
                        Waiting::Knock { knock } => knock.why.clear(),
                        Waiting::NetAnswer { asked } => {
                            asked.why.clear();
                            asked.answer.clear();
                        }
                        _ => {}
                    }
                }
            }
            blocking.extend(open.into_iter().map(place));
            let unread = active.engine.unread_answers(now()).into_iter();
            let unread = unread.map(|item| {
                let item = shorten(item);
                (item.timestamp.millis, Waiting::Answer { item })
            });
            answers.extend(unread.map(place));
            Ok::<_, DaemonError>(())
        });
    }
    if by.reads >= READS_ROUTER {
        let name: Label = ROUTER.parse().map_err(|_| EngineError::Internal)?;
        let of_router = |item: Item| {
            let item = shorten(item);
            let entry = InboxItem {
                room: String::new(),
                room_name: name.clone(),
                what: Waiting::Answer { item: item.clone() },
            };
            (item.timestamp.millis, entry)
        };
        answers.extend(router::unread(house).into_iter().map(of_router));
    }
    blocking.sort_by_key(|(since, _)| *since);
    answers.sort_by_key(|(since, _)| *since);
    let all = blocking.into_iter().chain(answers);
    let (items, more) = fit(all.map(|(_, item)| item), MAX_BYTES);
    Ok(Reply::Inbox { items, more })
}

fn shorten(mut item: Item) -> Item {
    if let Event::Answer(answer) = &mut item.event
        && answer.text.len() > MAX_ANSWER
    {
        let end = answer.text.floor_char_boundary(MAX_ANSWER);
        answer.text.truncate(end);
        answer.text.push('…');
    }
    item
}

/// As many as may be sent at once, and whether there are more.
fn fit(all: impl Iterator<Item = InboxItem>, max_bytes: usize) -> (Vec<InboxItem>, bool) {
    let (mut items, mut bytes) = (Vec::new(), 0);
    for item in all {
        bytes += serde_json::to_vec(&item).map_or(0, |json| json.len());
        // One alone always fits.
        if items.len() >= INBOX_ITEMS || (bytes > max_bytes && !items.is_empty()) {
            return (items, true);
        }
        items.push(item);
    }
    (items, false)
}

/// Remembers that the Human read these, and tells the other machines. No PIN is
/// needed, since none is needed to read them.
pub(crate) fn mark(hub: &Hub, answers: &[EntryId]) -> Result<(), DaemonError> {
    if hub.with(|active| active.engine.mark_read(answers, now()))? {
        // In `Facts::read`.
        hub.changed();
    }
    Ok(())
}

/// Takes over what the Human read on another machine, which can be off when it
/// matters. Whoever calls this tells the screens.
pub(crate) fn heard(hub: &Hub, machine: MachineId) {
    let read = hub.fleet.of(machine).map(|facts| facts.read);
    let Some(read) = read.filter(|read| !read.is_empty()) else {
        return;
    };
    // If this fails, nothing is lost: the answers are shown once more.
    let _ = hub.with(|active| {
        let engine = &mut active.engine;
        // Another Human has no say in it.
        match engine.is_member(machine) && engine.is_same_human(machine) {
            true => engine.learn_read(&read, now()),
            false => Ok(false),
        }
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn waits(since: u64) -> InboxItem {
        let agent = "one@alpha".parse().unwrap();
        InboxItem {
            room: "00".into(),
            room_name: "home".parse().unwrap(),
            what: Waiting::Leaderless {
                agent,
                since,
                removed: false,
            },
        }
    }

    #[test]
    fn the_human_is_asked_only_while_nobody_leads() {
        let agent: murmur_core::Address = "one@alpha".parse().unwrap();
        let away = Leading::Away {
            agent: agent.clone(),
            since: 7,
            restartable: false,
            failure: None,
            missing: None,
            removed: false,
        };
        assert_eq!(leaderless(away), Some((7, waits(7).what)));
        for leading in [
            Leading::None,
            Leading::Here,
            Leading::Waiting {
                agent: agent.clone(),
                removed: false,
            },
            Leading::Waiting {
                agent,
                removed: true,
            },
            Leading::Starting {
                machine: "alpha".parse().unwrap(),
            },
        ] {
            assert_eq!(leaderless(leading), None);
        }
    }

    #[test]
    fn a_list_says_when_it_does_not_hold_everything() {
        let all = |count| (0..count).map(waits);
        let limit = INBOX_ITEMS as u64;
        let (items, more) = fit(all(limit), MAX_BYTES);
        assert_eq!((items.len(), more), (INBOX_ITEMS, false));
        let (items, more) = fit(all(limit + 1), MAX_BYTES);
        assert_eq!((items.len(), more), (INBOX_ITEMS, true));
        assert_eq!(items[0], waits(0));
        for (bytes, expected) in [(1, 1), (300, 2)] {
            let (items, more) = fit(all(9), bytes);
            assert!(items.len() <= expected && !items.is_empty() && more);
        }
    }
}
