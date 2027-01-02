//! An agent that was lent has a level of its own. Every other one has that of the access.

use murmur_core::Address;
use murmur_proto::ShareLevel;

use super::Borrowed;

impl Borrowed {
    fn level_for(&self, who: &Address) -> ShareLevel {
        let loan = self.agent(who).and_then(|agent| agent.loan);
        loan.unwrap_or(self.level)
    }

    /// Whether this Human may answer what this agent asks.
    pub fn may_answer_for(&self, who: &Address) -> bool {
        self.level_for(who) >= ShareLevel::Answer
    }

    pub fn may_write_to(&self, who: &Address) -> bool {
        self.level_for(who) == ShareLevel::Full
    }
}
