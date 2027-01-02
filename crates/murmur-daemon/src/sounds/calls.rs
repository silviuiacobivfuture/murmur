//! What wants a sound. It is what the inbox lists, which every screen shows, and what the
//! notifications tell. There is no list of its own here: a new kind of either needs a
//! place in `of_waiting` or `of_activity` before it compiles.

use std::collections::{HashMap, HashSet};

use murmur_core::MachineId;
use murmur_proto::{
    Activity, AgentStatus, Author, DIALOG_MILLIS, Direction, EntryId, Item, LastTurn, Mark, Moving,
    NewsKind, ProblemKind, SignIn, SoundCall, TaskState, TurnEnd, Waiting, WarningKind,
};

use super::{borrowed, floor::At};
use crate::{
    DaemonError,
    house::House,
    hub::{Active, Hub, lock, now},
    inbox, own, page, tasks,
};

/// What is older than this when it is heard of is from a time of absence.
const LATE_MILLIS: u64 = 60_000;

/// The same number on every machine, for the same thing.
pub(super) fn key(parts: &[&[u8]]) -> u64 {
    let mut hasher = blake3::Hasher::new();
    for part in parts {
        hasher.update(&(part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    let mut first = [0; 8];
    first.copy_from_slice(&hasher.finalize().as_bytes()[..8]);
    u64::from_le_bytes(first)
}

fn of_entry(id: &EntryId) -> u64 {
    key(&[b"entry", &id.author.0, &id.sequence.to_le_bytes()])
}

/// Something that is so now.
pub(super) struct Open {
    call: SoundCall,
    /// In Unix milliseconds by the clock of whoever wrote it. 0 if nobody says.
    since: u64,
    author: Option<MachineId>,
    /// The Human may be in front of it at first.
    waits: bool,
}

impl Open {
    pub(super) fn new(news: NewsKind, key: u64, since: u64) -> Self {
        Self {
            call: SoundCall {
                key,
                kind: news.group(),
                news: Some(news),
                late: false,
                again: false,
            },
            since,
            author: None,
            waits: false,
        }
    }

    pub(super) fn entry(news: NewsKind, id: &EntryId, since: u64) -> Self {
        Self {
            author: Some(id.author),
            ..Self::new(news, of_entry(id), since)
        }
    }

    fn again(mut self) -> Self {
        self.call.again = true;
        self
    }
}

fn of_waiting(what: &Waiting, foreign: &[String], since: u64) -> Option<Open> {
    let whose = |is_other: bool, own: NewsKind| match is_other {
        true => NewsKind::Person,
        false => own,
    };
    Some(match what {
        Waiting::Approval { item } => {
            let news = whose(item.other_human.is_some(), NewsKind::Message);
            Open::entry(news, &item.id, since)
        }
        Waiting::Question { item } => {
            let news = whose(item.other_human.is_some(), NewsKind::Question);
            Open::entry(news, &item.id, since)
        }
        Waiting::Dialog { item } => Open {
            waits: true,
            ..Open::entry(
                whose(item.other_human.is_some(), NewsKind::Permission),
                &item.id,
                since,
            )
        },
        Waiting::Leaderless { agent, .. } => {
            let key = key(&[b"lead", agent.to_string().as_bytes()]);
            Open::new(NewsKind::Leaderless, key, since).again()
        }
        Waiting::Answer { item } => Open::entry(NewsKind::Answer, &item.id, since),
        Waiting::Change { change } => {
            let is_other = foreign.iter().any(|name| *name == *change.machine.as_str());
            // Their own wish is no news for them.
            if !is_other && change.by == Author::Human {
                return None;
            }
            Open::entry(whose(is_other, NewsKind::Change), &change.id, since)
        }
        Waiting::Task { task, wish } => {
            let parts = [task.key.as_bytes(), format!("{wish:?}").as_bytes()].concat();
            let key = key(&[b"wish", &parts, &task.since.to_le_bytes()]);
            Open::new(NewsKind::Task, key, since)
        }
        Waiting::Context { proposal } => {
            if !proposal.is_yours && proposal.human.is_none() {
                // An answer to what the Human proposed.
                return Some(Open::entry(NewsKind::Answer, &proposal.id, since));
            }
            Open::entry(
                whose(proposal.human.is_some(), NewsKind::Change),
                &proposal.id,
                since,
            )
        }
        Waiting::Limit { notice } => {
            let (agent, at) = (notice.agent.to_string(), &notice.reached);
            let parts = [b"limit", agent.as_bytes(), at.limit.word().as_bytes()];
            let key = key(&[&parts.concat(), &at.since.to_le_bytes()]);
            Open::new(NewsKind::Limit, key, since)
        }
        Waiting::Rule { notice } => {
            let (id, ended) = (&notice.rule.id, [u8::from(notice.ended.is_some())]);
            let key = key(&[b"rule", &id.author.0, &id.sequence.to_le_bytes(), &ended]);
            Open::new(NewsKind::Limit, key, since)
        }
        Waiting::Wish { wish } => Open::entry(NewsKind::AgentWish, &wish.id, since),
        Waiting::Knock { knock } => Open::entry(NewsKind::RoomWish, &knock.id, since),
        Waiting::NetAnswer { asked } => {
            let key = key(&[b"net answer", asked.id.as_bytes(), &since.to_le_bytes()]);
            Open::new(NewsKind::RoomAnswer, key, since)
        }
        Waiting::Update { notice } => {
            let key = key(&[b"release", notice.release.version.as_bytes()]);
            Open::new(NewsKind::Version, key, 0)
        }
        // It follows an update, which the Human began. Roles are from before 0.9.
        Waiting::Versions { .. } | Waiting::Role { .. } => return None,
    })
}

fn of_warning(kind: WarningKind) -> NewsKind {
    match kind {
        WarningKind::DiskFull => NewsKind::DiskFull,
        WarningKind::TooHot => NewsKind::TooHot,
        WarningKind::NoNotices => NewsKind::Problem,
        WarningKind::MemoryShort | WarningKind::Other => NewsKind::MemoryShort,
    }
}

/// What the notifications tell besides, which only this machine knows.
pub(super) fn of_activity(activity: &Activity) -> Option<SoundCall> {
    let call = |news: NewsKind, key, again| {
        Some(SoundCall {
            key,
            kind: news.group(),
            news: Some(news),
            late: false,
            again,
        })
    };
    match activity {
        Activity::Moved(transfer) if transfer.cancelled || transfer.what == Moving::Message => None,
        Activity::Moved(transfer) => {
            let kind = match transfer.direction {
                _ if transfer.failed => NewsKind::NotSent,
                _ if transfer.done < transfer.total => return None,
                Direction::Receiving => NewsKind::Received,
                Direction::Sending => return None,
            };
            let number = transfer.id.to_le_bytes();
            let key = key(&[b"transfer", &number, &now().to_le_bytes()]);
            call(kind, key, false)
        }
        // The facts of the machine have it.
        Activity::Problem(failure) if ProblemKind::of(&failure.code) == ProblemKind::Warning => {
            None
        }
        Activity::Problem(failure) => {
            let key = key(&[b"problem", failure.code.as_bytes()]);
            call(NewsKind::Problem, key, true)
        }
        // The inbox has it.
        Activity::ApprovalNeeded(_) => None,
        Activity::StatusChanged
        | Activity::HistoryChanged
        | Activity::ContinuePaste
        | Activity::OpenSsh { .. }
        | Activity::Sound { .. } => None,
    }
}

/// Somebody signed in on the page, which all machines hear of.
fn of_page(house: &House) -> Vec<(u64, u64)> {
    let of = |one: &SignIn| (key(&[b"sign in", &one.device.0]), one.at);
    page::sign_ins(house).iter().map(of).collect()
}

/// Tasks, agents and machines of one room, as the lists show them.
fn of_room(hub: &Hub, active: &Active, watch: &mut Agents) -> Vec<Open> {
    let engine = &active.engine;
    let mut open = Vec::new();
    for task in tasks::all(hub, active) {
        let task = task.info;
        let since = task.since.to_le_bytes();
        let of = |what: &str| key(&[b"task", task.key.as_bytes(), what.as_bytes(), &since]);
        if task.state == TaskState::Done {
            open.push(Open::new(NewsKind::TaskDone, of("done"), task.since));
        }
        let is_stuck =
            |mark: &&Mark| matches!(mark, Mark::Silent | Mark::AgentAway | Mark::Error { .. });
        if task.state.is_open() && task.marks.iter().any(|mark| is_stuck(&mark)) {
            open.push(Open::new(NewsKind::Stuck, of("stuck"), task.since));
        }
    }
    for (id, _) in engine.machines() {
        if !engine.is_same_human(id) {
            continue;
        }
        let is_this = id == engine.id();
        let facts = match is_this {
            true => Some(hub.fleet.own(engine)),
            false => hub.fleet.of(id),
        };
        let facts = facts.unwrap_or_default();
        for warning in &facts.warnings {
            // The same machine has another key in each room, but the warning is one.
            let about = format!("{:?} {}", warning.kind, warning.about);
            let key = key(&[b"warning", about.as_bytes(), &warning.since.to_le_bytes()]);
            open.push(Open::new(of_warning(warning.kind), key, warning.since));
        }
        for (agent, last) in &facts.turns {
            if matches!(last.end, TurnEnd::Error { .. }) {
                let at = last.at.to_le_bytes();
                let key = key(&[b"turn", &id.0, agent.as_str().as_bytes(), &at]);
                open.push(Open::new(NewsKind::Stopped, key, last.at));
            }
        }
        let agents = match is_this {
            true => engine.agents(),
            false => engine.agents_on(id),
        };
        for agent in agents {
            let who = (id, agent.name.to_string());
            if agent.status == AgentStatus::Working {
                watch.working.insert(who);
                continue;
            }
            if watch.working.remove(&who) {
                watch.ended.insert(who.clone(), agent.since);
            }
            if watch.ended.get(&who) != Some(&agent.since) {
                continue;
            }
            let at = agent.since.to_le_bytes();
            let key = key(&[b"ended", &id.0, agent.name.as_str().as_bytes(), &at]);
            // Its Claude is open again since then.
            let is_past = |last: &&LastTurn| matches!(last.end, TurnEnd::Closed | TurnEnd::Gone);
            let last = facts.turns.get(&agent.name).filter(|last| !is_past(last));
            let kind = match (agent.status, last) {
                (AgentStatus::Offline, _) => NewsKind::Stopped,
                // It goes on by itself, the Human stopped it, or it is told above.
                (_, Some(_)) => continue,
                _ => NewsKind::TurnEnded,
            };
            open.push(Open::new(kind, key, agent.since));
        }
    }
    open
}

/// Whose turn runs, to notice its end.
#[derive(Default)]
struct Agents {
    working: HashSet<(MachineId, String)>,
    ended: HashMap<(MachineId, String), u64>,
}

/// What was so at the last look.
#[derive(Default)]
struct Room {
    agents: Agents,
    known: HashSet<u64>,
}

#[derive(Default)]
pub(super) struct Watch {
    rooms: HashMap<[u8; 16], Room>,
    /// Told once they are this old.
    waiting: Vec<(At, [u8; 16], SoundCall)>,
}

/// What a look found.
#[derive(Default)]
pub(super) struct News {
    pub(super) calls: Vec<SoundCall>,
    /// Over before it was told.
    pub(super) over: HashSet<u64>,
}

impl Watch {
    /// Looks at all rooms. What is there at the first look at a room makes no sound: the
    /// daemon began again, or the Human just entered it.
    pub(super) fn look(&mut self, house: &House, at: At) -> News {
        let mut news = News::default();
        let mut there = HashSet::new();
        let signed_in = of_page(house);
        // What the router says is in the group, and in no room.
        for place in house.rooms_and_group() {
            let hub = &place.hub;
            let Some(id) = hub.room_id() else { continue };
            there.insert(id);
            let is_new = !self.rooms.contains_key(&id);
            let room = self.rooms.entry(id).or_default();
            let is_group = own::is_group(hub);
            let found = hub.with(|active| {
                if is_group {
                    let unread = active.engine.unread_of_router(now()).into_iter();
                    let of =
                        |item: Item| Open::entry(NewsKind::Answer, &item.id, item.timestamp.millis);
                    return Ok(unread.map(of).collect());
                }
                let foreign = active.engine.machines().into_iter();
                let foreign = foreign.filter(|(id, _)| !active.engine.is_same_human(*id));
                let foreign: Vec<_> = foreign.map(|(_, name)| name.to_string()).collect();
                let waiting = inbox::open(house, hub, active).into_iter();
                let unread = active.engine.unread_answers(now()).into_iter();
                let unread = unread.map(|item| (item.timestamp.millis, Waiting::Answer { item }));
                let waiting = waiting.chain(unread);
                let mut open: Vec<_> = waiting
                    .filter_map(|(since, what)| of_waiting(&what, &foreign, since))
                    .collect();
                open.extend(of_room(hub, active, &mut room.agents));
                open.extend(borrowed::of(hub, active));
                let signed_in = signed_in.iter();
                open.extend(signed_in.map(|(key, at)| Open::new(NewsKind::SignIn, *key, *at)));
                Ok::<_, DaemonError>(open)
            });
            // Damage in one room must not silence the others.
            let Ok(found) = found else { continue };
            let now_open: HashSet<_> = found.iter().map(|open| open.call.key).collect();
            let over = room.known.difference(&now_open);
            news.over.extend(over.copied());
            for open in found {
                if !room.known.contains(&open.call.key) && !is_new {
                    let call = SoundCall {
                        late: is_late(hub, &open),
                        ..open.call
                    };
                    match open.waits && !call.late {
                        true => self.waiting.push((at + DIALOG_MILLIS, id, call)),
                        false => news.calls.push(call),
                    }
                }
            }
            room.known = now_open;
        }
        self.rooms.retain(|id, _| there.contains(id));
        let rooms = &self.rooms;
        self.waiting.retain(|(due, id, call)| {
            let is_open = rooms
                .get(id)
                .is_some_and(|room| room.known.contains(&call.key));
            if is_open && *due <= at {
                news.calls.push(*call);
            }
            is_open && *due > at
        });
        news
    }

    pub(super) fn next(&self) -> Option<At> {
        self.waiting.iter().map(|(due, ..)| *due).min()
    }
}

/// Clocks may differ, so how far the one of its author is off counts for it.
fn is_late(hub: &Hub, open: &Open) -> bool {
    if open.since == 0 || open.since == u64::MAX {
        return false;
    }
    let skew = open
        .author
        .and_then(|author| lock(&hub.links).get(&author)?.skew());
    now().saturating_sub(open.since) > LATE_MILLIS.saturating_add(skew.unwrap_or(0))
}
