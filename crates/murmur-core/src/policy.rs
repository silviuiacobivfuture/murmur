//! What happens when a message arrives for an agent.

use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::{CoreError, Label};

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

/// What a team says about messages between two of its members. Only for a team
/// that both share, and only where both belong to the same Human.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeamSays<'a> {
    pub team: &'a Label,
    /// For the receiver as a member of it.
    pub member: Option<Policy>,
    /// For all members.
    pub all: Option<Policy>,
}

/// The line that counted, see [`resolve`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "line", rename_all = "snake_case")]
pub enum Line {
    /// The receiver, as a member of this team.
    Member {
        team: Label,
    },
    /// The receiver, everywhere.
    Agent,
    Team {
        team: Label,
    },
    Machine,
    Default,
}

/// What happens with a message from one agent to another, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verdict {
    pub policy: Policy,
    pub because: Line,
}

/// The one rule for approvals. The first line that is set counts: the receiver as
/// a member of a team they share, the receiver itself, the team, its machine,
/// and else murmur asks. If several teams differ in the same line, the strictest
/// counts, and of equal ones the first.
pub fn resolve(shared: &[TeamSays<'_>], agent: Option<Policy>, machine: Option<Policy>) -> Verdict {
    let strictest = |line: fn(&TeamSays<'_>) -> Option<Policy>| {
        let set = shared
            .iter()
            .filter_map(|says| Some((line(says)?, says.team)));
        set.min_by_key(|(policy, _)| policy.strictness())
    };
    let (policy, because) = if let Some((policy, team)) = strictest(|says| says.member) {
        (policy, Line::Member { team: team.clone() })
    } else if let Some(policy) = agent {
        (policy, Line::Agent)
    } else if let Some((policy, team)) = strictest(|says| says.all) {
        (policy, Line::Team { team: team.clone() })
    } else if let Some(policy) = machine {
        (policy, Line::Machine)
    } else {
        (Policy::default(), Line::Default)
    };
    Verdict { policy, because }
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

    /// The example of the guide: desk asks, @shop is auto, web asks in @shop.
    #[test]
    fn the_first_line_that_is_set_counts() {
        use Policy::{Ask, Auto, Block, Inbox};
        let (shop, audit): (Label, Label) = ("shop".parse().unwrap(), "audit".parse().unwrap());
        let says = |team, member, all| TeamSays { team, member, all };
        let member = |team: &Label| Line::Member { team: team.clone() };
        let team = |team: &Label| Line::Team { team: team.clone() };
        let in_shop = says(&shop, None, Some(Auto));
        for (shared, agent, machine, policy, because) in [
            (vec![in_shop], None, Some(Ask), Auto, team(&shop)),
            (
                vec![says(&shop, Some(Ask), Some(Auto))],
                None,
                Some(Ask),
                Ask,
                member(&shop),
            ),
            (vec![], None, Some(Ask), Ask, Line::Machine),
            (vec![in_shop], Some(Inbox), Some(Ask), Inbox, Line::Agent),
            (
                vec![in_shop, says(&audit, None, Some(Ask))],
                None,
                None,
                Ask,
                team(&audit),
            ),
            (
                vec![
                    says(&shop, Some(Auto), Some(Auto)),
                    says(&audit, None, Some(Block)),
                ],
                Some(Block),
                None,
                Auto,
                member(&shop),
            ),
            (
                vec![
                    says(&shop, Some(Inbox), None),
                    says(&audit, Some(Ask), None),
                ],
                None,
                None,
                Ask,
                member(&audit),
            ),
            (
                vec![says(&shop, None, None)],
                None,
                None,
                Ask,
                Line::Default,
            ),
        ] {
            assert_eq!(
                resolve(&shared, agent, machine),
                Verdict { policy, because }
            );
        }
    }

    #[test]
    fn without_teams_nothing_changes() {
        let all = [
            None,
            Some(Policy::Ask),
            Some(Policy::Auto),
            Some(Policy::Inbox),
            Some(Policy::Block),
        ];
        for agent in all {
            for machine in all {
                let old = Policy::resolve(agent, machine).policy;
                assert_eq!(resolve(&[], agent, machine).policy, old);
            }
        }
    }
}
