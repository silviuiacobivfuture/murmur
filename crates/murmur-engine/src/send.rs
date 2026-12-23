//! Writes messages to agents and teams.

use murmur_core::{Address, Label, MachineId, Recipient};
use murmur_proto::{AgentInfo, Attachment, Delivery, EntryId, Event, Message, Sender, Sent};

use crate::{
    Engine, EngineError,
    engine::{MAX_FILES, MAX_TEXT},
};

/// The content of a message to send.
#[derive(Debug, Clone, Default)]
pub struct Draft {
    pub text: String,
    pub attachments: Vec<Attachment>,
    pub reply_to: Option<EntryId>,
}

impl Engine {
    /// Sends to an agent, or to every member of a team except the sender.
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
        let hops = match &from {
            Sender::User => 0,
            Sender::Agent(name) => self.agents.named(name).ok_or(EngineError::NotEnabled)?.hops,
        };
        let (recipients, team) = match to {
            Recipient::Agent(address) => {
                self.require_agent(address)?;
                (vec![address.clone()], None)
            }
            Recipient::Team(team) => (self.reachable(team, &from)?, Some(team.clone())),
        };
        let ids = self.transact(now, |engine| {
            let mut ids = Vec::with_capacity(recipients.len());
            for to in &recipients {
                let message = Message {
                    from: from.clone(),
                    machine: engine.require_machine(&to.machine)?,
                    to: to.clone(),
                    team: team.clone(),
                    text: draft.text.clone(),
                    attachments: draft.attachments.clone(),
                    reply_to: draft.reply_to,
                    hops,
                };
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

    fn reachable(&self, team: &Label, from: &Sender) -> Result<Vec<Address>, EngineError> {
        let own = self.own_name()?;
        let is_sender = |member: &Address| {
            member.machine == own && matches!(from, Sender::Agent(name) if *name == member.agent)
        };
        let members: Vec<_> = self
            .teams()
            .into_iter()
            .filter(|info| info.name == *team)
            .flat_map(|info| info.members)
            .filter(|member| !is_sender(member))
            .collect();
        if members.is_empty() {
            return Err(EngineError::UnknownTeam(team.clone()));
        }
        Ok(members)
    }

    /// Fails if the machine is not in the session, or is known not to have the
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
            Ok(())
        } else {
            Err(EngineError::UnknownAgent(address.clone()))
        }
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
