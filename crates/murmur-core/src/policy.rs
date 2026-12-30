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

impl Policy {
    /// How much passes without the Human: the least comes first.
    fn strictness(self) -> u8 {
        match self {
            Self::Block => 0,
            Self::Ask => 1,
            Self::Inbox => 2,
            Self::Auto => 3,
        }
    }

    /// Whether more passes without the Human than with `other`.
    pub fn is_looser_than(self, other: Self) -> bool {
        self.strictness() > other.strictness()
    }

    /// The one with which less passes without the Human.
    pub fn stricter(self, other: Self) -> Self {
        match self.is_looser_than(other) {
            true => other,
            false => self,
        }
    }
}

/// Which setting decided the policy, so interfaces can explain it. Machines of
/// every version read it, so it gets no new kinds. See [`Line`] for those that
/// depend on who writes.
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

/// The line that counted, see [`resolve`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum Line {
    /// The receiver.
    Agent,
    /// Between the agents of the room.
    Room,
    /// The receiver's machine.
    Machine,
    Default,
    /// A team said so until 0.4, and it lets less pass than any of these.
    Kept,
}

/// What happens with a message from one agent to another, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub policy: Policy,
    pub because: Line,
}

/// The one rule for approvals. The first line that is set counts: the receiver, the
/// room, the receiver's machine. `kept` can only make it stricter.
pub fn resolve(
    agent: Option<Policy>,
    room: Option<Policy>,
    machine: Option<Policy>,
    kept: Option<Policy>,
) -> Verdict {
    let lines = [
        (agent, Line::Agent),
        (room, Line::Room),
        (machine, Line::Machine),
        (Some(Policy::default()), Line::Default),
    ];
    let set = lines.into_iter().find_map(|(set, line)| Some((set?, line)));
    let (policy, because) = set.unwrap_or((Policy::default(), Line::Default));
    match kept.filter(|kept| policy.is_looser_than(*kept)) {
        Some(policy) => Verdict {
            policy,
            because: Line::Kept,
        },
        None => Verdict { policy, because },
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

    /// The example of the guide: web asks, the room is auto, desk is inbox.
    #[test]
    fn the_first_line_that_is_set_counts() {
        use Policy::{Ask, Auto, Block, Inbox};
        let all = [None, Some(Block), Some(Ask), Some(Inbox), Some(Auto)];
        let line = |verdict: Verdict| (verdict.policy, verdict.because);
        let (web, room, desk) = (Some(Ask), Some(Auto), Some(Inbox));
        assert_eq!(line(resolve(web, room, desk, None)), (Ask, Line::Agent));
        assert_eq!(line(resolve(None, room, desk, None)), (Auto, Line::Room));
        assert_eq!(
            line(resolve(None, None, desk, None)),
            (Inbox, Line::Machine)
        );
        assert_eq!(line(resolve(None, None, None, None)), (Ask, Line::Default));
        // What is kept from a team never lets more pass.
        for agent in all {
            for room in all {
                for kept in all {
                    let plain = resolve(agent, room, desk, None).policy;
                    let with = resolve(agent, room, desk, kept).policy;
                    assert_eq!(with, kept.map_or(plain, |kept| kept.stricter(plain)));
                }
            }
        }
    }
}
