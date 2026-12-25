//! What happens when a message arrives for an agent.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::CoreError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Policy {
    /// Notify the Human and deliver after approval.
    #[default]
    Ask,
    /// Deliver and wake the agent immediately.
    Auto,
    /// Deliver on the agent's next turn.
    Inbox,
    /// Reject and tell the sender.
    Block,
}

impl FromStr for Policy {
    type Err = CoreError;

    fn from_str(value: &str) -> Result<Self, CoreError> {
        match value {
            "ask" => Ok(Self::Ask),
            "auto" => Ok(Self::Auto),
            "inbox" => Ok(Self::Inbox),
            "block" => Ok(Self::Block),
            other => Err(CoreError::UnknownPolicy(other.into())),
        }
    }
}

/// Which setting decided the policy, so interfaces can explain it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PolicySource {
    Agent,
    Machine,
    Default,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolved {
    pub policy: Policy,
    pub source: PolicySource,
}

impl Policy {
    /// Applies the most specific setting: agent, then machine, then default.
    pub fn resolve(agent: Option<Self>, machine: Option<Self>) -> Resolved {
        let (policy, source) = match (agent, machine) {
            (Some(policy), _) => (policy, PolicySource::Agent),
            (None, Some(policy)) => (policy, PolicySource::Machine),
            (None, None) => (Self::default(), PolicySource::Default),
        };
        Resolved { policy, source }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn most_specific_setting_wins() {
        let resolved = Policy::resolve(Some(Policy::Block), Some(Policy::Auto));
        assert_eq!(resolved.policy, Policy::Block);
        let resolved = Policy::resolve(None, Some(Policy::Auto));
        assert_eq!(resolved.source, PolicySource::Machine);
    }

    #[test]
    fn unset_policy_asks_the_user() {
        assert_eq!(Policy::resolve(None, None).policy, Policy::Ask);
    }
}
