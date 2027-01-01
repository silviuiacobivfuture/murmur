//! What the map says: who is there, what each agent does, and who talks to whom.

use std::collections::{HashMap, HashSet};

use murmur_core::{Address, Label};
use murmur_proto::{
    AgentInfo, AgentStatus, ArrangeAsk, Delivery, EntryId, Item, MachineInfo, Request, RoomInfo,
    Waiting, WaitingChange,
};

use crate::{
    app::App,
    icons,
    look::{self, Look},
    model, names,
    text::{self, plain_line},
    theme::Tone,
    threads,
    views::home,
};

/// A line stays this long after its message, in milliseconds.
const TALK_LASTS: u64 = 5 * 60_000;
const MAX_LINES: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Is {
    Works,
    Waits,
    Stopped,
    Idle,
    Off,
}

impl Is {
    /// In the order in which they are told.
    const ALL: [Self; 5] = [
        Self::Works,
        Self::Waits,
        Self::Stopped,
        Self::Idle,
        Self::Off,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Works => icons::LIGHTNING,
            Self::Waits => icons::HAND_PALM,
            Self::Stopped => icons::WARNING,
            Self::Idle => icons::CHECK_CIRCLE,
            Self::Off => icons::WIFI_SLASH,
        }
    }

    pub fn word(self, count: usize) -> &'static str {
        match self {
            Self::Works if count == 1 => "works",
            Self::Works => "work",
            Self::Waits if count == 1 => "waits for you",
            Self::Waits => "wait for you",
            Self::Stopped => "stopped",
            Self::Idle => "idle",
            Self::Off => "offline",
        }
    }

    pub fn tone(self) -> Tone {
        match self {
            Self::Works => Tone::Agent,
            Self::Waits | Self::Stopped => Tone::Warn,
            Self::Idle | Self::Off => Tone::Plain,
        }
    }

    fn of(status: AgentStatus, is_online: bool) -> Self {
        match status {
            _ if !is_online => Self::Off,
            AgentStatus::Working => Self::Works,
            AgentStatus::Idle => Self::Idle,
            AgentStatus::Offline => Self::Off,
        }
    }
}

/// How many there are of each, which also says what the marks mean.
pub fn counts(all: impl Iterator<Item = Is>) -> Vec<(Is, usize)> {
    let mut counts = Is::ALL.map(|is| (is, 0));
    for one in all {
        for (is, count) in &mut counts {
            *count += usize::from(*is == one);
        }
    }
    counts.into_iter().filter(|(_, count)| *count > 0).collect()
}

pub fn told(counts: &[(Is, usize)]) -> Vec<String> {
    let words = counts.iter();
    words
        .map(|(is, count)| format!("{count} {}", is.word(*count)))
        .collect()
}

/// By room and address: the agents that wait for the Human. The cards in the Inbox say
/// for what.
pub struct WaitingAgents(HashSet<(String, Address)>);

impl WaitingAgents {
    pub fn of(app: &App) -> Self {
        let open = app.inbox.open();
        let all = open
            .iter()
            .filter_map(|entry| Some((entry.room.clone(), home::who_waits(app, entry)?)));
        Self(all.collect())
    }

    pub fn has(&self, room: &str, who: &Address) -> bool {
        self.0
            .iter()
            .any(|(there, agent)| there == room && agent == who)
    }
}

/// The last message between two agents of the shown room.
pub struct Talk {
    pub id: EntryId,
    pub from: Address,
    pub to: Address,
    /// For the Human, who has to let it pass.
    pub waits: bool,
    pub at: u64,
}

impl Talk {
    pub fn is_between(&self, one: &Address, other: &Address) -> bool {
        (&self.from, &self.to) == (one, other) || (&self.from, &self.to) == (other, one)
    }
}

/// Newest first, one for every two agents.
pub fn talks(app: &App) -> Vec<Talk> {
    let mut found: Vec<Talk> = Vec::new();
    let mut add = |item: &Item| {
        let names = &app.model.names;
        let Some(message) = threads::message(item) else {
            return;
        };
        let Some(from) = names.author(item, message) else {
            return;
        };
        let to = names.receiver(message);
        let is_there = |who: &Address| app.model.agent(who).is_some();
        if from == to || !is_there(&from) || !is_there(&to) {
            return;
        }
        if !found.iter().any(|one| one.is_between(&from, &to)) {
            found.push(Talk {
                id: item.id,
                from,
                to,
                waits: item.state == Some(Delivery::AwaitingApproval),
                at: item.timestamp.millis,
            });
        }
    };
    for entry in app.inbox.open().iter() {
        if let Waiting::Approval { item } = &entry.what
            && app.is_here(&entry.room)
        {
            add(item);
        }
    }
    let now = text::now();
    let recent = app.model.history.oldest_first().rev();
    recent
        .take_while(|item| now.saturating_sub(item.timestamp.millis) < TALK_LASTS)
        .for_each(|item| add(item));
    found.sort_by_key(|talk| std::cmp::Reverse(talk.at));
    found.truncate(MAX_LINES);
    found
}

/// A move that waits for a machine that is away: its agent, and the ID of the room.
pub fn move_of(change: &WaitingChange) -> Option<(&Label, &str)> {
    match &change.change {
        Request::Arrange(ArrangeAsk::MoveAgent { agent, to }) => Some((agent, to)),
        _ => None,
    }
}

/// One agent as the map shows it.
pub struct Fact {
    pub to: Address,
    pub title: String,
    pub is: Is,
    pub words: String,
    pub icon: &'static str,
    pub is_lead: bool,
    pub subagents: usize,
    /// It does nothing, and nobody talks to it.
    pub is_quiet: bool,
}

pub fn fact(
    app: &App,
    machine: &MachineInfo,
    agent: &AgentInfo,
    waiting: &WaitingAgents,
    talks: &[Talk],
) -> Fact {
    let to = names::address(machine, agent);
    let Look { icon, word, tone } = look::agent_of(machine, agent);
    let talk = talks.iter().find(|talk| talk.from == to);
    let status = app.model.status.iter();
    let moves = status
        .flat_map(|status| &status.waiting)
        .filter(|one| one.machine == machine.name)
        .filter_map(move_of)
        .find(|(name, _)| **name == agent.name);
    let is = match (waiting.has(&app.here(), &to), tone) {
        (true, _) => Is::Waits,
        (_, Tone::Warn) => Is::Stopped,
        _ => Is::of(agent.status, machine.online),
    };
    let activity = match plain_line(&agent.activity, 120) {
        _ if is != Is::Works => word.to_string(),
        activity if activity.is_empty() => "Working".into(),
        activity => activity,
    };
    let titled = |talk: &Talk| app.model.title(&talk.to);
    let words = match (is, talk, moves) {
        (Is::Waits, Some(talk), _) if talk.waits => format!("Waits, to {}", titled(talk)),
        (Is::Waits, ..) => "Waits for you".into(),
        (_, _, Some((_, room))) => format!("Moves to {} later", app.room_called(room)),
        (Is::Works, Some(talk), _) => format!("To {} · {activity}", titled(talk)),
        (Is::Idle | Is::Off, Some(talk), _) => format!("To {}", titled(talk)),
        _ => activity,
    };
    let is_lead = app.model.is_lead(&to);
    let talks = talks.iter().any(|talk| talk.from == to || talk.to == to);
    let facts = machine.facts.as_ref().filter(|_| machine.online);
    let running = facts.and_then(|facts| facts.subagents.get(&agent.name));
    Fact {
        title: model::title(agent),
        is,
        words,
        icon: if is == Is::Waits { is.icon() } else { icon },
        is_lead,
        subagents: running.map_or(0, |running| running.len()),
        is_quiet: matches!(is, Is::Idle | Is::Off) && moves.is_none() && !is_lead && !talks,
        to,
    }
}

/// The agents of a room that is not shown, those that work first. `None` if its daemon
/// does not tell.
pub fn members(room: &RoomInfo, waiting: &WaitingAgents) -> Option<Vec<Is>> {
    if room.members.is_empty() {
        return None;
    }
    let all = room.members.iter().flat_map(|machine| {
        machine.agents.iter().map(|agent| {
            let to = Address {
                agent: agent.name.clone(),
                machine: machine.name.clone(),
            };
            match Is::of(agent.status, machine.online) {
                _ if waiting.has(&room.id, &to) => Is::Waits,
                Is::Idle if agent.is_stopped => Is::Stopped,
                is => is,
            }
        })
    });
    let mut all: Vec<_> = all.collect();
    all.sort();
    Some(all)
}

/// Two agents, whoever wrote to the other one.
pub type Pair = [String; 2];

/// The last message between each two agents, to notice a new one.
pub type Heard = HashMap<Pair, EntryId>;

pub fn pair(talk: &Talk) -> Pair {
    let mut pair = [talk.from.to_string(), talk.to.to_string()];
    pair.sort();
    pair
}
