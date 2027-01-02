//! What the window knows about the room, updated by the background thread.

use std::sync::Arc;

use murmur_core::{Address, EVERYBODY, Label, MachineId, Policy, PolicySource, Recipient, Verdict};
use murmur_proto::{
    AgentInfo, Delivery, Failure, MachineInfo, RoomSettings, Status, Transfer, Work, group_of,
};

use crate::{
    history::History,
    link::Update,
    look::{self, Look},
    names::{self, Names, Renames},
    outbox::Outbox,
    text,
    threads::Sorted,
};

/// Finished transfers kept for reference.
const MAX_TRANSFERS: usize = 100;

pub enum Connection {
    Connecting,
    Online,
    Offline(Failure),
}

pub struct Model {
    pub connection: Connection,
    /// When it was there last.
    pub seen: u64,
    /// The last known state. It is kept while disconnected.
    pub status: Option<Arc<Status>>,
    pub history: History,
    pub sorted: Sorted,
    pub names: Names,
    pub outbox: Outbox,
    /// Most recent first.
    pub transfers: Vec<Transfer>,
    pub unlocked: bool,
    /// How often the Human logged in here.
    pub logins: u32,
}

/// What the app has to do after an update.
pub enum Follow {
    Nothing,
    LoadOlder(murmur_core::Timestamp),
    Report(Failure),
    Renamed(Renames),
}

impl Model {
    pub fn new() -> Self {
        Self {
            connection: Connection::Connecting,
            seen: 0,
            status: None,
            history: History::default(),
            sorted: Sorted::default(),
            names: Names::default(),
            outbox: Outbox::default(),
            transfers: Vec::new(),
            unlocked: false,
            logins: 0,
        }
    }

    pub fn apply(&mut self, update: Update) -> Follow {
        match update {
            Update::Offline(failure) => {
                if self.is_online() {
                    self.seen = crate::text::now();
                }
                self.connection = Connection::Offline(failure);
                self.history.loading = false;
            }
            Update::Status(status) => {
                self.connection = Connection::Online;
                for transfer in &status.transfers {
                    self.moved(transfer.clone());
                }
                let old = self.status.replace(status.clone());
                let renamed = self.names.update(old.as_deref(), &status);
                self.outbox.update(&status);
                if !renamed.is_empty() {
                    self.sorted.invalidate();
                    self.sorted.update(&mut self.history, &self.names);
                    return Follow::Renamed(renamed);
                }
            }
            Update::History { before, items } => {
                self.connection = Connection::Online;
                let next = self.history.absorb(before, items);
                self.sorted.update(&mut self.history, &self.names);
                if let Some(before) = next {
                    return Follow::LoadOlder(before);
                }
            }
            Update::HistoryFailed(failure) => {
                self.history.loading = false;
                self.history.failure = Some(failure);
            }
            Update::Moved(transfer) => self.moved(transfer),
            Update::Unlocked(unlocked) => self.unlocked = unlocked,
            Update::Problem(failure) => return Follow::Report(failure),
            // Handled by the app, which knows what was asked.
            Update::Answer { .. }
            | Update::Gone(_)
            | Update::Inbox { .. }
            | Update::InboxFailed(_)
            | Update::NotRead(..) => {}
        }
        Follow::Nothing
    }

    fn moved(&mut self, transfer: Transfer) {
        match self
            .transfers
            .iter_mut()
            .find(|known| known.id == transfer.id)
        {
            Some(known) => *known = transfer,
            None => self.transfers.insert(0, transfer),
        }
        if self.transfers.len() > MAX_TRANSFERS
            && let Some(old) = self.transfers.iter().rposition(is_over)
        {
            self.transfers.remove(old);
        }
    }

    /// Whether the Human's own actions will ask for the PIN.
    pub fn is_locked(&self) -> bool {
        !self.unlocked && self.status.as_ref().is_some_and(|status| status.pin_set)
    }

    pub fn is_online(&self) -> bool {
        matches!(self.connection, Connection::Online)
    }

    /// Why nothing can be changed right now.
    pub fn blocked(&self) -> Option<&'static str> {
        match self.connection {
            Connection::Online => None,
            Connection::Connecting => Some("Still connecting to the murmur daemon"),
            Connection::Offline(_) => Some("Not connected to the murmur daemon"),
        }
    }

    /// Why the room cannot be changed from here, if it is another Human's.
    pub fn guest(&self) -> Option<String> {
        crate::people::guest(self.status.as_ref()?)
    }

    pub fn machine(&self, id: MachineId) -> Option<&MachineInfo> {
        self.status.as_ref()?.machines.iter().find(|m| m.id == id)
    }

    pub fn agent(&self, address: &Address) -> Option<(&MachineInfo, &AgentInfo)> {
        let machines = &self.status.as_ref()?.machines;
        let machine = machines.iter().find(|m| m.name == address.machine)?;
        let agent = machine.agents.iter().find(|a| a.name == address.agent)?;
        Some((machine, agent))
    }

    /// Every agent in the room, as addresses.
    pub fn agents(&self) -> impl Iterator<Item = Address> + '_ {
        self.status
            .iter()
            .flat_map(|status| &status.machines)
            .flat_map(|machine| {
                let agents = machine.agents.iter();
                agents.map(|agent| names::address(machine, agent))
            })
    }

    /// The name to show for an agent: the title of its Claude session if it has one.
    pub fn title(&self, address: &Address) -> String {
        self.agent(address)
            .map_or_else(|| address.agent.to_string(), |(_, agent)| title(agent))
    }

    pub fn title_of(&self, recipient: &Recipient) -> String {
        match recipient {
            Recipient::Agent(address) => self.title(address),
            Recipient::Group(_) => recipient.to_string(),
        }
    }

    /// What a chat is called where there is room for it. `@all` is for typing.
    pub fn talk_title(&self, with: &Recipient) -> String {
        let Recipient::Group(name) = with else {
            return self.title_of(with);
        };
        if name.as_str() == EVERYBODY {
            let room = self.status.as_ref().and_then(|status| status.room.as_ref());
            return room.map_or_else(|| "Whole room".into(), |room| format!("Whole room: {room}"));
        }
        let project = self.project_of(name);
        project.map_or_else(|| with.to_string(), |key| format!("Project: {key}"))
    }

    /// Who reads what is written there, inside a sentence.
    pub fn readers(&self, with: &Recipient) -> String {
        match with {
            Recipient::Agent(who) => self.words(who),
            Recipient::Group(name) => text::plural(self.count_in(name) as u64, "agent", "agents"),
        }
    }

    fn project_of(&self, group: &Label) -> Option<&str> {
        let mut projects = self.settings().into_iter().flat_map(|now| &now.projects);
        let found = projects.find(|one| group_of(&one.key) == group.as_str());
        found.map(|one| one.key.as_str())
    }

    /// How far a message to an agent got, and what that means.
    pub fn delivery(&self, state: Delivery, to: &Address) -> (Look, &'static str) {
        let status = self.status.as_ref();
        if let Some((machine, target)) = status.and_then(|status| versions_apart(status, to))
            && matches!(
                state,
                Delivery::Queued | Delivery::Ready | Delivery::Received
            )
        {
            return look::versions(machine, target);
        }
        match status.and_then(|status| status.hold(to, state)) {
            Some(hold) => look::hold(hold),
            None => (look::delivery(state), look::explain_delivery(state)),
        }
    }

    /// Whether the Human removed this conversation, and nothing was written in it
    /// since.
    pub fn is_taken_away(&self, with: &Recipient) -> bool {
        let status = self.status.iter().flat_map(|status| &status.removed_talks);
        let mut removed = status.filter(|one| one.with == *with);
        let last = self.sorted.thread(with).and_then(|t| t.entries.last());
        removed.any(|one| last.is_none_or(|last| last.item.timestamp <= one.at))
    }

    pub fn recipients(&self) -> Vec<Recipient> {
        let groups = self.groups().into_iter().map(Recipient::Group);
        groups.chain(self.agents().map(Recipient::Agent)).collect()
    }

    pub fn is_lead(&self, agent: &Address) -> bool {
        let status = self.status.as_ref();
        status.is_some_and(|status| status.lead.as_ref() == Some(agent))
    }

    pub fn settings(&self) -> Option<&RoomSettings> {
        self.status.as_ref().map(|status| &status.settings)
    }

    /// What an agent of this Human does in the room.
    pub fn work_of(&self, address: &Address) -> Option<&Work> {
        let agents = &self.settings()?.agents;
        agents.iter().find(|one| one.agent == *address)
    }

    /// What counts for messages of other agents to this one.
    pub fn reach(&self, address: &Address, agent: &AgentInfo) -> Verdict {
        match self.settings() {
            Some(settings) => settings.reach(address, agent.policy),
            None => RoomSettings::default().reach(address, agent.policy),
        }
    }

    /// Everybody, and those of each project.
    fn groups(&self) -> Vec<Label> {
        let projects = self.settings().map_or(&[][..], |now| &now.projects);
        let projects = projects.iter().map(|one| group_of(&one.key));
        let has_agents = self.agents().next().is_some();
        let all = has_agents.then(|| EVERYBODY.to_owned());
        let names = all.into_iter().chain(projects);
        names.filter_map(|name| name.parse().ok()).collect()
    }

    /// How many agents a message to this group reaches.
    pub fn count_in(&self, group: &Label) -> usize {
        if group.as_str() == EVERYBODY {
            return self.agents().count();
        }
        let agents = self.settings().map_or(&[][..], |now| &now.agents);
        let keys = agents.iter().filter_map(|one| one.project.as_deref());
        keys.filter(|key| group_of(key) == group.as_str()).count()
    }

    /// Every agent that a message to this group reaches.
    pub fn members_of(&self, group: &Label) -> Vec<Address> {
        if group.as_str() == EVERYBODY {
            return self.agents().collect();
        }
        let agents = self.settings().map_or(&[][..], |now| &now.agents);
        let is_in = |key: &str| group_of(key) == group.as_str();
        let agents = agents
            .iter()
            .filter(|one| one.project.as_deref().is_some_and(is_in));
        agents.map(|one| one.agent.clone()).collect()
    }

    /// Whether a machine is the one of this window.
    pub fn is_this(&self, name: &Label) -> bool {
        let mut machines = self.status.iter().flat_map(|status| &status.machines);
        machines.any(|machine| machine.is_this && machine.name == *name)
    }

    pub fn about_group(&self, group: &Label) -> String {
        if group.as_str() == EVERYBODY {
            return "Every agent of the room".into();
        }
        self.project_of(group).map_or_else(
            || "Not there any more".into(),
            |key| format!("Agents that work on the Plane project {key}"),
        )
    }

    pub fn active_transfers(&self) -> usize {
        self.transfers.iter().filter(|t| !is_over(t)).count()
    }
}

/// The machine that has to be updated before anything reaches this agent, and to
/// which version.
fn versions_apart<'a>(status: &'a Status, to: &Address) -> Option<(&'a str, &'a str)> {
    let versions = status.versions.as_ref()?;
    let of = |name: &Label| versions.machines.iter().find(|one| one.machine == *name);
    let own = status.machines.iter().find(|machine| machine.is_this)?;
    let (own, other) = (of(&own.name)?, of(&to.machine)?);
    let is_apart = own.machine != other.machine && own.version != other.version;
    let late = [other, own].into_iter().find(|one| !one.is_newest);
    late.filter(|_| is_apart)
        .map(|late| (late.machine.as_str(), versions.target.as_str()))
}

/// The policy of a machine. One with 0.1.6 or older does not say, but an agent
/// without its own reveals it.
pub fn machine_policy(machine: &MachineInfo) -> MachinePolicy {
    if let Some(known) = machine.facts.as_ref().and_then(|facts| facts.policy) {
        return match known.source {
            PolicySource::Default => MachinePolicy::Inherited,
            _ => MachinePolicy::Set(known.policy),
        };
    }
    for agent in &machine.agents {
        match agent.policy.source {
            PolicySource::Machine => return MachinePolicy::Set(agent.policy.policy),
            PolicySource::Default => return MachinePolicy::Inherited,
            PolicySource::Agent => {}
        }
    }
    MachinePolicy::Unknown
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MachinePolicy {
    Set(Policy),
    Inherited,
    /// An old version, and every agent has its own policy, or there are none.
    Unknown,
}

/// Which agents the policy of a machine is for.
pub fn policy_reach(machine: &MachineInfo) -> &'static str {
    let mut agents = machine.agents.iter();
    let all_own = agents.all(|agent| agent.policy.source == PolicySource::Agent);
    match all_own && !machine.agents.is_empty() {
        true => "for new agents. Each one below has its own, which counts instead",
        false => "for agents without their own",
    }
}

pub fn is_over(transfer: &Transfer) -> bool {
    transfer.failed || transfer.done >= transfer.total
}

/// The agent's title, which is untrusted, or its name without one.
pub fn title(agent: &AgentInfo) -> String {
    match text::one_line(&agent.title, 80) {
        title if title.is_empty() => agent.name.to_string(),
        title => title,
    }
}
