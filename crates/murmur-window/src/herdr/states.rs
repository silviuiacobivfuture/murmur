//! The states of herdr, and which one an agent has.

use std::collections::HashSet;

use eframe::egui::{Color32, Ui};
use murmur_core::{Address, Recipient};
use murmur_proto::{AgentStatus, InboxItem, Status, Waiting};

use super::{
    look,
    spaces::{Marks, Sort},
    tree::Shown,
};
use crate::{
    app::App, inbox::answerer, model, people, text::plural, theme::Palette, threads,
    views::home::who_waits,
};

/// The least urgent first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum State {
    /// It or its machine cannot be reached.
    Unknown,
    Idle,
    Working,
    /// It answered, and nobody has looked yet.
    Done,
    /// Something waits for the Human.
    Blocked,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Done => "done",
            Self::Blocked => "blocked",
        }
    }

    pub fn sign(self, marks: Marks) -> &'static str {
        match (self, marks) {
            (Self::Unknown, _) => "·",
            (Self::Idle, _) => "○",
            (_, Marks::Dots) => "●",
            (Self::Working, _) => "◐",
            (Self::Done, _) => "✓",
            (Self::Blocked, _) => "×",
        }
    }

    pub fn color(self, ui: &Ui) -> Color32 {
        let p = Palette::of(ui);
        match self {
            Self::Unknown => p.faint,
            Self::Idle => p.good,
            Self::Working => p.warn,
            Self::Done => look::extra(ui).teal,
            Self::Blocked => p.bad,
        }
    }
}

/// An agent of any session.
pub struct Agent {
    pub session: String,
    pub shown: Shown,
    pub who: Address,
    pub title: String,
    pub state: State,
    pub activity: String,
    pub folder: String,
    /// The other Human it belongs to.
    pub human: Option<String>,
}

/// A session, as a workspace.
pub struct SpaceInfo {
    pub id: String,
    /// What the session is called, and what the Human calls it here.
    pub own: String,
    pub name: String,
    pub about: String,
    pub is_guest: bool,
    pub waiting: usize,
}

/// If the daemon has only one session, it gives no ID for it.
const ONLY: &str = "only";

impl App {
    pub(crate) fn space_id(&self) -> String {
        self.session.clone().unwrap_or_else(|| ONLY.into())
    }

    /// Every session. With only one the status lists none.
    pub(crate) fn all_spaces(&self) -> Vec<SpaceInfo> {
        let label = |id: &str, name: &str| {
            let space = self.herdr.spaces.all.get(id);
            let label = space.map(|space| space.label.clone());
            let label = label.filter(|label| !label.is_empty());
            label.unwrap_or_else(|| name.to_owned())
        };
        let machines = |count: usize| plural(count as u64, "machine", "machines");
        if self.sessions().is_empty() {
            let status = self.model.status.as_ref();
            let only = status.and_then(|status| {
                let own = status.session.as_ref()?.to_string();
                let id = self.space_id();
                Some(SpaceInfo {
                    name: label(&id, &own),
                    id,
                    own,
                    about: machines(status.machines.len()),
                    is_guest: false,
                    waiting: 0,
                })
            });
            return only.into_iter().collect();
        }
        let infos = self.sessions().iter().map(|session| {
            let whose = people::mark(session);
            let own = session.name.to_string();
            SpaceInfo {
                id: session.id.clone(),
                name: label(&session.id, &own),
                own,
                is_guest: whose.is_some(),
                about: whose.unwrap_or_else(|| {
                    format!("{}, {} online", machines(session.machines), session.online)
                }),
                waiting: session.waiting,
            }
        });
        infos.collect()
    }

    /// Whether something that waits belongs to this workspace.
    pub(crate) fn is_in_space(&self, entry: &InboxItem, space: &str) -> bool {
        match space == self.space_id() {
            true => self.is_here(&entry.session),
            false => entry.session == space,
        }
    }

    /// Whom something concerns: who waits, or for the Human's own message its
    /// receiver.
    pub(crate) fn concerns(&self, entry: &InboxItem) -> Option<Address> {
        if let Waiting::Leaderless { agent, .. } = &entry.what {
            return Some(agent.clone());
        }
        who_waits(self, entry).or_else(|| match &entry.what {
            Waiting::Approval { item } => {
                let message = threads::message(item)?;
                Some(self.names_in(&entry.session).receiver(message))
            }
            _ => None,
        })
    }

    /// What an agent of a workspace waits for.
    pub(crate) fn waits_of(&self, space: &str, who: &Address) -> Vec<InboxItem> {
        let open = self.inbox.open();
        let is_its = |entry: &&InboxItem| {
            !matches!(entry.what, Waiting::Leaderless { .. })
                && self.is_in_space(entry, space)
                && self.concerns(entry).as_ref() == Some(who)
        };
        open.iter().filter(is_its).cloned().collect()
    }

    /// What waits in the shown session and belongs to no agent of it.
    pub(crate) fn strays(&self) -> Vec<InboxItem> {
        let open = self.inbox.open();
        let is_stray = |entry: &&InboxItem| {
            self.is_here(&entry.session)
                && (matches!(entry.what, Waiting::Leaderless { .. })
                    || self
                        .concerns(entry)
                        .is_none_or(|who| self.model.agent(&who).is_none()))
        };
        open.iter().filter(is_stray).cloned().collect()
    }

    /// Everybody in every workspace, in the order of the workspaces.
    pub(crate) fn every_agent(&self) -> Vec<Agent> {
        let here = self.space_id();
        let place = |entry: &InboxItem| match self.is_here(&entry.session) {
            true => here.clone(),
            false => entry.session.clone(),
        };
        let open = self.inbox.open();
        let blocked: HashSet<_> = open
            .iter()
            .filter(|entry| !matches!(entry.what, Waiting::Leaderless { .. }))
            .filter_map(|entry| Some((place(entry), self.concerns(entry)?)))
            .collect();
        let answers = self.inbox.new_answers();
        let answered: HashSet<_> = answers
            .iter()
            .filter_map(|entry| match answerer(self, entry)?.0 {
                Recipient::Agent(who) => Some((place(entry), who)),
                Recipient::Team(_) => None,
            })
            .collect();
        let mut all = Vec::new();
        for space in self.all_spaces() {
            let Some(status) = self.status_in(&space.id) else {
                continue;
            };
            for machine in &status.machines {
                for agent in &machine.agents {
                    let who = Address {
                        agent: agent.name.clone(),
                        machine: machine.name.clone(),
                    };
                    let key = (space.id.clone(), who);
                    let state = match agent.status {
                        _ if blocked.contains(&key) => State::Blocked,
                        _ if !machine.online => State::Unknown,
                        AgentStatus::Offline => State::Unknown,
                        AgentStatus::Working => State::Working,
                        _ if answered.contains(&key) => State::Done,
                        AgentStatus::Idle => State::Idle,
                    };
                    let (session, who) = key;
                    all.push(Agent {
                        session,
                        shown: Shown {
                            machine: machine.id,
                            agent: agent.name.clone(),
                        },
                        who,
                        title: model::title(agent),
                        state,
                        activity: agent.activity.clone(),
                        folder: agent.folder.clone(),
                        human: people::other(machine).map(Into::into),
                    });
                }
            }
        }
        all
    }

    fn status_in(&self, space: &str) -> Option<&Status> {
        match space == self.space_id() {
            true => self.model.status.as_deref(),
            false => self.herdr.others.known.get(space).map(AsRef::as_ref),
        }
    }
}

/// The agents of a workspace.
pub fn within<'a>(agents: &'a [Agent], space: &'a str) -> impl Iterator<Item = &'a Agent> {
    agents.iter().filter(move |agent| agent.session == space)
}

/// The most urgent first, or in the order they came.
pub fn sorted(agents: &[Agent], sort: Sort) -> Vec<&Agent> {
    let mut all: Vec<_> = agents.iter().collect();
    if sort == Sort::Priority {
        all.sort_by_key(|agent| std::cmp::Reverse(agent.state));
    }
    all
}

/// The most urgent state in a workspace.
pub fn of_space(agents: &[Agent], space: &SpaceInfo) -> State {
    let states = within(agents, &space.id).map(|agent| agent.state);
    states.max().unwrap_or(match space.waiting {
        0 => State::Unknown,
        _ => State::Blocked,
    })
}
