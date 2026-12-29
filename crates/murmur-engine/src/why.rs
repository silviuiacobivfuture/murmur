//! Says why a message between two agents is delivered, held or refused.

use murmur_core::{Address, Line, PolicySource, Verdict};

use crate::{Engine, EngineError};

impl Engine {
    /// Which setting decides about a message from one agent to another.
    pub fn why(&self, from: &Address, to: &Address) -> Result<Verdict, EngineError> {
        self.require_agent(from)?;
        self.require_agent(to)?;
        let machine = self.require_machine(&to.machine)?;
        let agents = match machine == self.id() {
            true => self.agents(),
            false => self.agents_on(machine),
        };
        let found = agents.into_iter().find(|agent| agent.name == to.agent);
        let found = found.ok_or_else(|| EngineError::UnknownAgent(to.clone()))?;
        let because = match found.policy.source {
            PolicySource::Agent => Line::Agent,
            PolicySource::Machine => Line::Machine,
            PolicySource::Default => Line::Default,
        };
        let policy = found.policy.policy;
        Ok(Verdict { policy, because })
    }
}
