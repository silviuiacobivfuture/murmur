//! Says why a message between two agents is delivered, held or refused.

use murmur_core::{Address, Verdict};
use murmur_proto::AgentRef;

use crate::{Engine, EngineError};

impl Engine {
    /// Which setting decides about a message from one agent to another.
    pub fn why(&self, from: &Address, to: &Address) -> Result<Verdict, EngineError> {
        let agent = |address: &Address| {
            self.require_agent(address)?;
            Ok::<_, EngineError>(AgentRef {
                machine: self.require_machine(&address.machine)?,
                agent: address.agent.clone(),
            })
        };
        Ok(self.verdict(&agent(from)?, &agent(to)?))
    }
}
