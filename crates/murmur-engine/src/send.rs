//! Writes messages to agents and groups of them.

use murmur_core::{Address, Label, MachineId, Recipient};
use murmur_proto::{
    AgentInfo, AgentRef, Attachment, Delivery, EntryId, Event, Message, Reason, Sender, Sent,
};

use crate::{
    Engine, EngineError,
    engine::{MAX_FILES, MAX_TEXT},
    steer::{MAX_REASON, cut},
};

/// The content of a message to send.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<EntryId>,
    /// Why an agent sends it, and what follows, for the Human to decide.
    pub why: String,
    pub next: String,
    /// In a message from the Human: agents may write to each other about it
    /// without asking.
    pub together: bool,
    /// It begins something new, so earlier messages do not count towards
    /// `MAX_HOPS`.
    pub begins: bool,
}

impl Engine {
    /// Sends to an agent, or to every agent of a group except the sender.
    pub fn send(
        &mut self,
        from: Sender,
        to: &Recipient,
        draft: Draft,
        now: u64,
    ) -> Result<Vec<Sent>, EngineError> {
        if draft.text.len() > MAX_TEXT {
            return Err(EngineError::TextTooLong(draft.text.len()));
        }
        if draft.attachments.len() > MAX_FILES {
            return Err(EngineError::TooManyFiles(draft.attachments.len()));
        }
        if !draft.attachments.is_empty() {
            self.require_space()?;
        }
        let (hops, task) = match &from {
            Sender::User => (0, None),
            Sender::Agent(name) => {
                let agent = self.agents.named(name).ok_or(EngineError::NotEnabled)?;
                let hops = if draft.begins { 0 } else { agent.hops };
                (hops, agent.task)
            }
        };
        let reason = Reason {
            why: cut(&draft.why, MAX_REASON),
            next: cut(&draft.next, MAX_REASON),
            task,
            together: draft.together && from == Sender::User,
        };
        let (recipients, group) = match to {
            Recipient::Agent(address) => {
                self.require_agent(address)?;
                (vec![address.clone()], None)
            }
            Recipient::Group(group) => (self.reachable(group, &from)?, Some(group.clone())),
        };
        let ids = self.transact(now, |engine| {
            let mut ids = Vec::with_capacity(recipients.len());
            for to in &recipients {
                let message = Message {
                    from: from.clone(),
                    machine: engine.require_machine(&to.machine)?,
                    to: to.clone(),
                    group: group.clone(),
                    text: draft.text.clone(),
                    attachments: draft.attachments.clone(),
                    reply_to: draft.reply_to,
                    hops,
                };
                if reason != Reason::default() {
                    engine.explain_next(reason.clone(), now)?;
                }
                ids.push(engine.record(Event::Message(message), now)?);
            }
            engine.route_arrivals(now)?;
            Ok(ids)
        })?;
        let sent = ids.into_iter().zip(recipients).map(|(id, to)| Sent {
            id,
            to,
            state: self.state(id).unwrap_or(Delivery::Queued),
        });
        Ok(sent.collect())
    }

    /// Records the reason for the message that is recorded next.
    pub(crate) fn explain_next(&mut self, reason: Reason, now: u64) -> Result<(), EngineError> {
        let author = self.id();
        let message = EntryId {
            author,
            sequence: self.versions.seen(author) + 2,
        };
        self.record(Event::Reason { message, reason }, now)?;
        Ok(())
    }

    fn reachable(&self, group: &Label, from: &Sender) -> Result<Vec<Address>, EngineError> {
        let own = self.id();
        let is_sender = |one: &AgentRef| {
            one.machine == own && matches!(from, Sender::Agent(name) if *name == one.agent)
        };
        let members = self.members_of(group).into_iter();
        let others = members.filter(|one| !is_sender(one));
        let mut others: Vec<_> = others.filter_map(|one| self.address_of(&one)).collect();
        others.sort_by_key(ToString::to_string);
        match others.is_empty() {
            true => Err(EngineError::UnknownGroup(group.clone())),
            false => Ok(others),
        }
    }

    /// Fails if the machine is not in the room, or is known not to have the
    /// agent. Without a list from that machine yet, it decides on arrival.
    pub(crate) fn require_agent(&self, address: &Address) -> Result<(), EngineError> {
        let machine = self.require_machine(&address.machine)?;
        let has = |agents: &[AgentInfo]| agents.iter().any(|agent| agent.name == address.agent);
        let known = if machine == self.id() {
            has(&self.agents.list())
        } else {
            self.remote_agents
                .get(&machine)
                .is_none_or(|agents| has(agents))
        };
        if known {
            return Ok(());
        }
        Err(match self.renamed_to(address) {
            Some(new) => EngineError::AgentRenamed(address.clone(), new),
            None => EngineError::UnknownAgent(address.clone()),
        })
    }

    pub(crate) fn require_machine(&self, name: &Label) -> Result<MachineId, EngineError> {
        self.members
            .find(name)
            .ok_or_else(|| EngineError::UnknownMachine(name.clone()))
    }

    pub(crate) fn own_name(&self) -> Result<Label, EngineError> {
        self.members.name(self.id()).ok_or(EngineError::Internal)
    }
}
