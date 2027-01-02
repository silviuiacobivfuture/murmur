//! Controls that work from any machine in the room. A change to another
//! machine travels through the log, and that machine carries it out.

use murmur_core::{Address, Label, MachineId, NameError, Named, Policy, check_name};
use murmur_proto::{Delivery, EntryId, Event, Item, Order, Scope};

use crate::{Engine, EngineError};

impl Engine {
    pub fn rename_machine(
        &mut self,
        machine: &Label,
        name: Label,
        now: u64,
    ) -> Result<(), EngineError> {
        let id = self.require_machine(machine)?;
        self.require_same_human(id)?;
        match self.members.find(&name) {
            Some(other) if other != id => {
                let taken: Vec<_> = self.machines().into_iter().map(|one| one.1).collect();
                Err(NameError::taken(Named::Machine, &name, None, &taken).into())
            }
            Some(_) => Ok(()),
            None => {
                check_name(Named::Machine, name.as_str())?;
                let replaced = self.members.named_at(id);
                self.record_over(replaced, Event::MachineRenamed { machine: id, name }, now)?;
                Ok(())
            }
        }
    }

    /// Sets a policy without asking anybody. For what a client asks, see
    /// `ask_change`.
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
        self.require_same_human(machine)?;
        self.change_policy(machine, agent, policy, now)
    }

    pub(crate) fn change_policy(
        &mut self,
        machine: MachineId,
        agent: Option<Label>,
        policy: Option<Policy>,
        now: u64,
    ) -> Result<(), EngineError> {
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

    /// Without a word about the lead, see `dismiss_agent`.
    pub(crate) fn remove_agent(&mut self, address: &Address, now: u64) -> Result<(), EngineError> {
        self.require_agent(address)?;
        let machine = self.require_machine(&address.machine)?;
        self.require_same_human(machine)?;
        let agent = address.agent.clone();
        if machine == self.id() {
            return self.apply_dismissal(&agent, now);
        }
        self.record(Event::AgentDismissed { machine, agent }, now)?;
        Ok(())
    }

    /// The answer of the Human whose agent gets the message.
    pub(crate) fn decision(&self, message: EntryId) -> Option<bool> {
        let receiver = self.messages.receiver(message)?;
        self.messages.decision(message, self.human_of(receiver))
    }

    /// Messages on any machine of this Human that wait for an answer and have
    /// none yet.
    pub fn approvals(&self) -> Vec<Item> {
        // One that cannot be read now is shown again later.
        self.items(self.unanswered().collect()).unwrap_or_default()
    }

    fn unanswered(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.messages
            .open()
            .filter(|(id, message, state)| {
                *state == Delivery::AwaitingApproval
                    && self.is_same_human(message.machine)
                    && self.decision(*id).is_none()
            })
            .map(|(id, ..)| id)
    }

    pub fn decide(&mut self, message: EntryId, allow: bool, now: u64) -> Result<(), EngineError> {
        if let Some(open) = self.messages.open_message(message) {
            self.require_same_human(open.machine)?;
        }
        if !self.unanswered().any(|id| id == message) {
            return Err(EngineError::AlreadyDecided);
        }
        let own = self.id();
        let open = self.messages.open_message(message);
        if open.is_some_and(|open| open.machine == own) {
            return self.settle(message, allow, now);
        }
        // Also if the clock of the machine that wrote it is far ahead.
        let written = self.messages.written(message);
        self.record_over(written, Event::Decision { message, allow }, now)?;
        Ok(())
    }

    /// Carries out a change another machine asked this one to make.
    pub(crate) fn obey(&mut self, id: EntryId, event: &Event, now: u64) -> Result<(), EngineError> {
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
            Event::AgentNamed {
                machine,
                agent,
                name,
            } if *machine == own => match self.apply_name(agent, name.clone(), now) {
                // It left, or somebody else got the name first. Nothing changes then.
                Err(EngineError::Name(_) | EngineError::NotEnabled) => Ok(()),
                done => done,
            },
            Event::Order { machine, order } if *machine == own => {
                self.orders.push((id, order.clone()));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Asks machines to do something. Returns whether this one is among them.
    pub fn order(
        &mut self,
        machines: &[Label],
        order: &Order,
        now: u64,
    ) -> Result<bool, EngineError> {
        let own = self.id();
        let mut ids = Vec::new();
        for machine in machines {
            let id = self.require_machine(machine)?;
            self.require_same_human(id)?;
            ids.push(id);
        }
        let here = ids.contains(&own);
        ids.retain(|id| *id != own);
        self.transact(now, |engine| {
            for machine in ids {
                let order = order.clone();
                engine.record(Event::Order { machine, order }, now)?;
            }
            Ok(here)
        })
    }

    /// Orders from other machines that arrived since the last call, with how
    /// long ago they were given.
    pub fn take_orders(&mut self, now: u64) -> Vec<(Order, u64)> {
        let orders = std::mem::take(&mut self.orders);
        let age = |id: EntryId| {
            let found = self.items(vec![id]).unwrap_or_default();
            let given = found.first().map_or(0, |item| item.timestamp.millis);
            now.saturating_sub(given)
        };
        orders
            .into_iter()
            .map(|(id, order)| (order, age(id)))
            .collect()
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
