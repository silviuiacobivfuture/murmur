//! The texts that tell agents how to work: what is known of each, and what the Human
//! writes. What is not saved stays until the window closes, also when they look
//! elsewhere meanwhile.

mod asks;
mod kept;
mod telling;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use murmur_core::Address;
use murmur_proto::{
    AgentInfo, AgentStatus, ContextInfo, ContextOf, ContextProposal, ContextRead, ContextWay,
    EntryId, Failure, HelpTurn, MAX_CONTEXT, MachineInfo, Status,
};

pub use telling::Telling;

use crate::{kit::Undo, names, text};

const FRESH: Duration = Duration::from_secs(15);

/// The room by its ID, and the text in it.
pub type Key = (String, String);

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum Tab {
    #[default]
    Text,
    Claude,
    Counts,
    Versions,
    Proposals,
}

/// A conversation with Claude about one text. Nothing of it is saved.
#[derive(Default)]
pub struct Help {
    pub wish: String,
    /// What it was asked last.
    pub asked: String,
    pub is_without_facts: bool,
    pub folder: bool,
    pub turns: Vec<HelpTurn>,
    /// What it proposes, and what it says about that.
    pub text: Option<(String, String)>,
    pub id: String,
    pub since: u64,
    pub failure: Option<Failure>,
}

/// An answer to a proposal while it is written.
#[derive(Default)]
pub struct Answering {
    pub text: Option<String>,
    /// What was typed before the Human looked at the changes again.
    pub kept: Option<String>,
    pub note: String,
}

/// What this Human proposes for the agent of another one.
#[derive(Default)]
pub struct Proposing {
    pub is_whole: bool,
    pub text: String,
    pub why: String,
}

pub struct Doc {
    pub of: ContextOf,
    pub info: Option<ContextInfo>,
    pub failure: Option<Failure>,
    /// What is written and not saved, and the version that it began with.
    pub draft: Option<String>,
    pub over: String,
    pub tab: Tab,
    /// Whose view of all texts is shown, and what that one gets.
    pub reader: Option<Address>,
    pub read: Option<(Address, Result<ContextRead, Failure>)>,
    pub open: Option<&'static str>,
    pub version: Option<String>,
    pub help: Help,
    pub wish: Proposing,
    pub answers: HashMap<EntryId, Answering>,
    at: Option<Instant>,
}

impl Doc {
    fn new(of: ContextOf) -> Self {
        Self {
            of,
            info: None,
            failure: None,
            draft: None,
            over: String::new(),
            tab: Tab::Text,
            reader: None,
            read: None,
            open: None,
            version: None,
            help: Help::default(),
            wish: Proposing::default(),
            answers: HashMap::new(),
            at: None,
        }
    }

    /// The saved text.
    pub fn now(&self) -> &str {
        self.info.as_ref().map_or("", ContextInfo::text)
    }

    pub fn now_id(&self) -> &str {
        self.info.as_ref().map_or("", ContextInfo::version)
    }

    pub fn shown(&self) -> &str {
        self.draft.as_deref().unwrap_or_else(|| self.now())
    }

    pub fn is_unsaved(&self) -> bool {
        self.draft.as_deref().is_some_and(|text| text != self.now())
    }

    /// Somebody else saved another text since this one was begun.
    pub fn is_behind(&self) -> bool {
        self.is_unsaved() && self.over != self.now_id()
    }

    pub fn most(&self) -> usize {
        self.info.as_ref().map_or(MAX_CONTEXT, |info| info.most)
    }

    pub fn edit(&mut self, text: String) {
        if self.draft.is_none() {
            self.over = self.now_id().to_owned();
        }
        let is_same = text == self.now() && self.over == self.now_id();
        self.draft = (!is_same).then_some(text);
    }
}

/// What a line that takes something back puts there again.
pub struct Before {
    key: Key,
    draft: Option<String>,
    over: String,
}

pub struct Texts {
    pub of: ContextOf,
    docs: HashMap<Key, Doc>,
    pub proposals: Vec<ContextProposal>,
    pub undo: Option<(Undo, Before)>,
    count: u64,
}

impl Default for Texts {
    fn default() -> Self {
        Self {
            of: ContextOf::Global,
            docs: HashMap::new(),
            proposals: Vec::new(),
            undo: None,
            count: 0,
        }
    }
}

fn name(of: &ContextOf) -> String {
    match of {
        ContextOf::Global => "global".into(),
        ContextOf::Room => "room".into(),
        ContextOf::Agent(agent) => agent.to_string(),
    }
}

impl Texts {
    pub fn doc(&mut self, room: &str) -> &mut Doc {
        let of = &self.of;
        let key = (room.to_owned(), name(of));
        let docs = &mut self.docs;
        docs.entry(key).or_insert_with(|| Doc::new(of.clone()))
    }

    fn of_key(&mut self, key: &Key) -> Option<&mut Doc> {
        self.docs.get_mut(key)
    }

    /// Those that this Human decides about.
    pub fn to_decide(&self, of: &ContextOf) -> Vec<ContextProposal> {
        let all = self.proposals.iter();
        all.filter(|one| one.is_yours && one.answer.is_none() && one.of == *of)
            .cloned()
            .collect()
    }

    /// Their own one for the agent of somebody else.
    pub fn mine(&self, of: &ContextOf) -> Option<&ContextProposal> {
        let mut all = self.proposals.iter();
        all.find(|one| !one.is_yours && one.of == *of)
    }
}

/// The agents of this Human, each with its machine.
pub fn own(status: &Status) -> Vec<(&MachineInfo, &AgentInfo)> {
    let machines = status.machines.iter().filter(|one| !one.is_foreign);
    let all = machines.flat_map(|one| one.agents.iter().map(move |agent| (one, agent)));
    all.collect()
}

/// Who hears of a change now, and who only once it starts.
pub fn when_it_counts(status: &Status, of: &ContextOf) -> String {
    let is_its = |machine: &MachineInfo, agent: &AgentInfo| match of {
        ContextOf::Agent(who) => names::address(machine, agent) == *who,
        ContextOf::Global | ContextOf::Room => true,
    };
    let all = own(status).into_iter();
    let (open, away): (Vec<_>, Vec<_>) = all
        .filter(|(machine, agent)| is_its(machine, agent))
        .partition(|(machine, agent)| machine.online && agent.status != AgentStatus::Offline);
    if matches!(of, ContextOf::Agent(_)) {
        return match open.is_empty() {
            true => "The agent gets it at its next start.".into(),
            false => "The agent hears it on its next turn.".into(),
        };
    }
    let (open, away) = (open.len() as u64, away.len() as u64);
    let mut parts = Vec::new();
    if open > 0 {
        let who = text::plural(open, "agent hears", "agents hear");
        parts.push(format!("{who} it on the next turn."));
    }
    if away > 0 {
        let who = text::plural(away, "agent gets", "agents get");
        parts.push(format!("{who} it at the next start."));
    }
    match parts.is_empty() {
        true => "Each new agent gets it at its start.".into(),
        false => parts.join(" "),
    }
}

/// As `ContextWish::over`: the whole text once a proposal is accepted.
pub fn whole(wish: &Proposing, now: &str) -> String {
    let way = match wish.is_whole {
        true => ContextWay::Replace,
        false => ContextWay::Add,
    };
    let wish = murmur_proto::ContextWish {
        way,
        text: wish.text.clone(),
        why: String::new(),
    };
    wish.over(now)
}
