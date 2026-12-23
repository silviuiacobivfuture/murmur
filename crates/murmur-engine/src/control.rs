//! Controls that work from any machine in the session. A change to another
//! machine travels through the log, and that machine carries it out.

use murmur_core::{Address, Label, Policy};
use murmur_proto::{Delivery, EntryId, Event, Item, Scope};

use crate::{Engine, EngineError};

impl Engine {
    pub fn rename_machine(
        &mut self,
        machine: &Label,
        name: Label,
        now: u64,
    ) -> Result<(), EngineError> {
        let id = self.require_machine(machine)?;
        match self.members.find(&name) {
            Some(other) if other != id => Err(EngineError::MachineNameTaken(name)),
            Some(_) => Ok(()),
            None => {
                let replaced = self.members.named_at(id);
                self.record_over(replaced, Event::MachineRenamed { machine: id, name }, now)?;
                Ok(())
            }
        }
    }

    pub fn set_policy(
        &mut self,
        scope: &Scope,
        policy: Option<Policy>,
        now: u64,
    ) -> Result<(), EngineError> {
        let (machine, agent) = match scope {
            Scope::Machine(machine) => (machine, None),
            Scope::Agent(address) => {
                self.require_agent(address)?;
                (&address.machine, Some(address.agent.clone()))
            }
        };
        let machine = self.require_machine(machine)?;
        if machine == self.id() {
            return self.transact(now, |engine| engine.apply_policy(agent.as_ref(), policy));
        }
        let event = Event::PolicySet {
            machine,
            agent,
            policy,
        };
        self.record(event, now)?;
        Ok(())
    }

    pub fn dismiss_agent(&mut self, address: &Address, now: u64) -> Result<(), EngineError> {
        self.require_agent(address)?;
        let machine = self.require_machine(&address.machine)?;
        let agent = address.agent.clone();
        if machine == self.id() {
            return self.apply_dismissal(&agent, now);
        }
        self.record(Event::AgentDismissed { machine, agent }, now)?;
        Ok(())
    }

    /// Messages on any machine that wait for an answer and have none yet.
    pub fn approvals(&self) -> Vec<Item> {
        // One that cannot be read now is shown again later.
        self.items(self.unanswered().collect()).unwrap_or_default()
    }

    fn unanswered(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.messages
            .open()
            .filter(|(id, _, state)| {
                *state == Delivery::AwaitingApproval && self.messages.decision(*id).is_none()
            })
            .map(|(id, ..)| id)
    }

    pub fn decide(&mut self, message: EntryId, allow: bool, now: u64) -> Result<(), EngineError> {
        if !self.unanswered().any(|id| id == message) {
            return Err(EngineError::AlreadyDecided);
        }
        let own = self.id();
        let open = self.messages.open_message(message);
        if open.is_some_and(|open| open.machine == own) {
            return self.settle(message, allow, now);
        }
        self.record(Event::Decision { message, allow }, now)?;
        Ok(())
    }

    /// Carries out a change another machine asked this one to make.
    pub(crate) fn obey(&mut self, event: &Event, now: u64) -> Result<(), EngineError> {
        let own = self.id();
        match event {
            Event::PolicySet {
                machine,
                agent,
                policy,
            } if *machine == own => self.apply_policy(agent.as_ref(), *policy),
            Event::AgentDismissed { machine, agent } if *machine == own => {
                self.apply_dismissal(agent, now)
            }
            _ => Ok(()),
        }
    }

    /// An agent that left before the change arrived needs none.
    fn apply_policy(
        &mut self,
        agent: Option<&Label>,
        policy: Option<Policy>,
    ) -> Result<(), EngineError> {
        match agent {
            None => self.agents.machine_policy = policy,
            Some(name) => {
                if let Some(agent) = self.agents.addressed(name) {
                    agent.policy = policy;
                }
            }
        }
        self.save_agents()
    }

    fn apply_dismissal(&mut self, agent: &Label, now: u64) -> Result<(), EngineError> {
        match self.agents.session_of(agent) {
            Some(session) => self.disable_agent(&session, now),
            None => Ok(()),
        }
    }
}
