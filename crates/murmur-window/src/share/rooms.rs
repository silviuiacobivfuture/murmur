//! The rooms of others, as their machines show them: one for each person and room.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use murmur_core::{Address, Label, Timestamp};
use murmur_proto::{
    AgentStatus, Ask, Danger, Dialog, EntryId, Event, Failure, GuestAgent, GuestView, Item,
    Message, Question, Sender, ShareInfo, ShareLevel, SharedState, SharedView,
};

use super::words;
use crate::threads;

/// As many messages as come with one look.
pub const PAGE: usize = 50;

/// What the daemon said of one room, and when.
#[derive(Default)]
pub struct Told {
    pub given: Vec<ShareInfo>,
    pub got: Vec<ShareInfo>,
    pub views: Vec<SharedView>,
    pub at: u64,
}

impl Told {
    pub fn is_shared(&self) -> bool {
        !(self.given.is_empty() && self.got.is_empty() && self.views.is_empty())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    /// Given, and not looked at yet.
    Coming,
    Open,
    Away,
    Ended,
}

/// A machine of the other person.
#[derive(Clone)]
pub struct There {
    pub machine: Label,
    pub how: How,
    pub view: Option<Box<GuestView>>,
}

/// More of the history of a machine than came with the look.
#[derive(Clone, Default)]
pub struct Older {
    pub items: Vec<Item>,
    pub is_all: bool,
    pub is_loading: bool,
    pub failure: Option<Failure>,
}

/// What waits there, by what it is.
#[derive(Clone, Copy)]
pub enum What<'a> {
    Dialog(&'a Dialog),
    Question(&'a Question),
    Approval(&'a Message),
}

#[derive(Clone, Copy)]
pub struct Entry<'a> {
    pub what: What<'a>,
    pub item: &'a Item,
    pub machine: &'a Label,
}

impl Entry<'_> {
    /// The agent that waits, or that is written to.
    pub fn who(&self) -> Address {
        let agent = match self.what {
            What::Dialog(dialog) => &dialog.from,
            What::Question(question) => &question.from,
            What::Approval(message) => return message.to.clone(),
        };
        Address {
            agent: agent.clone(),
            machine: self.item.machine.clone(),
        }
    }
}

/// A room of another person, or what this Human may do in it.
#[derive(Clone)]
pub struct Borrowed {
    pub key: String,
    /// The ID of the room of this machine in which it was given.
    pub room: String,
    pub room_name: String,
    pub human: Option<Label>,
    pub level: ShareLevel,
    pub until: Option<u64>,
    pub trusted: Vec<Danger>,
    pub machines: Vec<There>,
    /// How much later it is on the machine of the owner.
    skew: i64,
    pub how: How,
    /// The daemon does not name it any more.
    pub is_gone: bool,
    /// The Human has seen that it ended.
    pub is_read: bool,
    pub older: HashMap<Label, Older>,
    /// What waited there, for the label of a text that was not sent.
    pub titles: HashMap<EntryId, String>,
}

pub fn key(room: &str, human: Option<&Label>) -> String {
    format!("shared {room} {}", human.map_or("", Label::as_str))
}

/// Puts what the daemon said of one room together by person.
pub fn read(room: &str, room_name: &str, told: &Told, now: u64) -> Vec<Borrowed> {
    let mut all: Vec<Borrowed> = Vec::new();
    let mut of = |human: &Option<Label>| -> usize {
        if let Some(found) = all.iter().position(|one| one.human == *human) {
            return found;
        }
        all.push(Borrowed {
            key: key(room, human.as_ref()),
            room: room.into(),
            room_name: room_name.into(),
            human: human.clone(),
            level: ShareLevel::View,
            until: None,
            trusted: Vec::new(),
            machines: Vec::new(),
            skew: 0,
            how: How::Coming,
            is_gone: false,
            is_read: false,
            older: HashMap::new(),
            titles: HashMap::new(),
        });
        all.len() - 1
    };
    let places: Vec<_> = told.got.iter().map(|share| of(&share.human)).collect();
    let views: Vec<_> = told.views.iter().map(|view| of(&view.human)).collect();
    for (at, share) in places.into_iter().zip(&told.got) {
        let one = &mut all[at];
        (one.level, one.until) = (share.level, share.until);
        one.trusted = share.trusted.clone();
    }
    for (at, seen) in views.into_iter().zip(&told.views) {
        let one = &mut all[at];
        let (how, view) = match &seen.state {
            SharedState::Open(view) => (How::Open, Some(view.clone())),
            SharedState::Away => (How::Away, None),
            SharedState::Ended => (How::Ended, None),
        };
        if let Some(view) = &view {
            (one.level, one.until) = (view.level, view.until);
            one.skew = view.now as i64 - told.at as i64;
        }
        let machine = seen.machine.clone();
        one.machines.push(There { machine, how, view });
    }
    for one in &mut all {
        one.how = one.how_at(now);
    }
    all
}

impl Borrowed {
    /// By the clock of the owner's machine, which counts.
    pub fn clock(&self, now: u64) -> u64 {
        now.saturating_add_signed(self.skew)
    }

    pub fn is_over(&self, now: u64) -> bool {
        self.until.is_some_and(|until| self.clock(now) >= until)
    }

    fn how_at(&self, now: u64) -> How {
        let all = &self.machines;
        if self.is_over(now) {
            How::Ended
        } else if all.iter().any(|one| one.how == How::Open) {
            How::Open
        } else if all.is_empty() {
            How::Coming
        } else if all.iter().all(|one| one.how == How::Ended) {
            How::Ended
        } else {
            How::Away
        }
    }

    pub fn is_ended(&self) -> bool {
        self.how == How::Ended
    }

    pub fn owner(&self) -> String {
        words::person(self.human.as_ref())
    }

    pub fn title(&self) -> String {
        format!("Room of {}", self.owner())
    }

    /// How it is, in one sentence. The line on top and the lists say the same.
    pub fn state(&self, now: u64) -> String {
        if self.is_ended() {
            return "Your access ended".into();
        }
        let time = match self.until {
            Some(until) => words::left(until, self.clock(now)),
            None => format!("until {} ends it", self.owner()),
        };
        format!("{}, {time}", words::you_may(self.level))
    }

    pub fn may_answer(&self) -> bool {
        self.level >= ShareLevel::Answer
    }

    pub fn may_write(&self) -> bool {
        self.level == ShareLevel::Full
    }

    /// Whether the owner has to say yes first.
    pub fn asks_for(&self, danger: Danger) -> bool {
        !self.trusted.contains(&danger)
    }

    pub fn views(&self) -> impl Iterator<Item = &GuestView> {
        self.machines.iter().filter_map(|one| one.view.as_deref())
    }

    /// What waits there: what Claude asks, then questions, then messages between agents.
    pub fn entries(&self) -> Vec<Entry<'_>> {
        let mut all = Vec::new();
        for view in self.views() {
            let machine = &view.machine;
            let mut add = |item, what| {
                all.push(Entry {
                    what,
                    item,
                    machine,
                })
            };
            for item in &view.dialogs {
                if let Event::Dialog(dialog) = &item.event {
                    add(item, What::Dialog(dialog));
                }
            }
            for item in &view.questions {
                if let Event::Question(question) = &item.event {
                    add(item, What::Question(question));
                }
            }
            for item in &view.approvals {
                if let Some(message) = threads::message(item) {
                    add(item, What::Approval(message));
                }
            }
        }
        all
    }

    /// Whether something is there, and no word of it. The daemon leaves the words out until
    /// the Human logs in.
    pub fn is_veiled(&self) -> bool {
        let is_silent = |view: &GuestView| {
            let mut agents = view.agents.iter();
            view.history.is_empty()
                && agents.all(|agent| agent.title.is_empty() && agent.activity.is_empty())
        };
        let has_words = |entry: &Entry<'_>| match entry.what {
            What::Dialog(dialog) => match &dialog.ask {
                Ask::Questions(all) => !all.is_empty(),
                Ask::Permission(permission) => !permission.detail.is_empty(),
            },
            What::Question(question) => !question.text.is_empty(),
            What::Approval(message) => !(message.text.is_empty() && message.attachments.is_empty()),
        };
        let entries = self.entries();
        self.views().all(is_silent)
            && !entries.iter().any(has_words)
            && !(entries.is_empty() && self.agents().is_empty())
    }

    pub fn agents(&self) -> Vec<(&GuestAgent, Address)> {
        let all = self.views().flat_map(|view| {
            let machine = &view.machine;
            view.agents.iter().map(move |agent| {
                let address = Address {
                    agent: agent.name.clone(),
                    machine: machine.clone(),
                };
                (agent, address)
            })
        });
        all.collect()
    }

    pub fn agent(&self, who: &Address) -> Option<&GuestAgent> {
        let mut all = self.agents().into_iter();
        all.find(|(_, other)| other == who).map(|(agent, _)| agent)
    }

    pub fn is_open_on(&self, machine: &Label) -> bool {
        self.views().any(|view| view.machine == *machine)
    }

    pub fn away(&self) -> Vec<&str> {
        let away = self.machines.iter().filter(|one| one.how == How::Away);
        away.map(|one| one.machine.as_str()).collect()
    }

    /// Messages, newest first: what each look brought, and what was asked for besides.
    pub fn said(&self, who: Option<&Address>) -> Vec<Arc<Item>> {
        let mut known = HashSet::new();
        let mut all = Vec::new();
        for view in self.views() {
            let older = self.older.get(&view.machine);
            let older = older.into_iter().flat_map(|older| &older.items);
            for item in view.history.iter().chain(older) {
                let item = threads::as_message(&Arc::new(item.clone()));
                let Some(message) = threads::message(&item) else {
                    continue;
                };
                let author = author(&item, message);
                let is_its =
                    who.is_none_or(|who| message.to == *who || author.as_ref() == Some(who));
                if is_its && known.insert(item.id) {
                    all.push(item);
                }
            }
        }
        all.sort_by_key(|item| std::cmp::Reverse(item.timestamp));
        all
    }

    /// Whether a machine may have more than what is known.
    pub fn may_have_older(&self, machine: Option<&Label>) -> bool {
        self.on(machine)
            .any(|view| match self.older.get(&view.machine) {
                Some(older) => !older.is_all,
                None => view.history.len() >= PAGE,
            })
    }

    /// The views of one machine, or of all.
    pub fn on(&self, machine: Option<&Label>) -> impl Iterator<Item = &GuestView> {
        self.views()
            .filter(move |view| machine.is_none_or(|machine| view.machine == *machine))
    }

    /// Before which moment the next page of a machine begins.
    pub fn oldest(&self, view: &GuestView) -> Option<Timestamp> {
        let older = self.older.get(&view.machine);
        let older = older.into_iter().flat_map(|older| &older.items);
        let all = view.history.iter().chain(older);
        all.map(|item| item.timestamp).min()
    }

    /// Whether what was asked of the owner still is not done, as far as the agent shows it.
    pub fn still_waits(&self, danger: Danger, who: &Address) -> bool {
        let agent = self.agent(who);
        match danger {
            _ if self.is_ended() => false,
            Danger::RemoveAgent => agent.is_some() || self.how != How::Open,
            Danger::StartUnasked => agent.is_none_or(|agent| agent.status == AgentStatus::Offline),
            Danger::LooserPolicy => true,
        }
    }
}

/// The agent that wrote a message, which is on the machine that sent it.
pub fn author(item: &Item, message: &Message) -> Option<Address> {
    match &message.from {
        Sender::Agent(agent) => Some(Address {
            agent: agent.clone(),
            machine: item.machine.clone(),
        }),
        _ => None,
    }
}
