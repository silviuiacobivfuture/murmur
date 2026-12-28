//! What a message waits for that has reached the machine of its agent. Its own
//! state does not say, because nothing happens to it until then.

use murmur_core::{Address, Recipient};

use crate::{AgentStatus, Delivery, MachineInfo, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// The Claude is closed, and gets it when it is opened again.
    Claude,
    /// The machine went away with it.
    Machine,
}

impl Status {
    /// What still keeps a message from its agent. `None` if nothing does.
    pub fn hold(&self, to: &Address, state: Delivery) -> Option<Hold> {
        if !matches!(state, Delivery::Ready | Delivery::Received) {
            return None;
        }
        let machine = self.machine_named(to)?;
        let agent = machine.agents.iter().find(|agent| agent.name == to.agent)?;
        if !machine.online {
            return Some(Hold::Machine);
        }
        (agent.status == AgentStatus::Offline).then_some(Hold::Claude)
    }

    /// Whether an agent or a team was there and is not any more. A machine that
    /// is away may not have told its agents yet, so they are not taken for gone.
    pub fn is_gone(&self, with: &Recipient) -> bool {
        if self.session.is_none() {
            return false;
        }
        match with {
            Recipient::Team(name) => !self.teams.iter().any(|team| team.name == *name),
            Recipient::Agent(address) => self.machine_named(address).is_none_or(|machine| {
                let is_told =
                    machine.is_this || machine.facts.is_some() || !machine.agents.is_empty();
                is_told && !machine.agents.iter().any(|a| a.name == address.agent)
            }),
        }
    }

    fn machine_named(&self, address: &Address) -> Option<&MachineInfo> {
        self.machines.iter().find(|m| m.name == address.machine)
    }
}
