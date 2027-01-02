//! Why a limit, or a rule with an end, cannot be like that.

use crate::LimitKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LimitRefused {
    /// An agent asked for it, or a program in its name.
    ByHand,
    Number(LimitKind),
    OfOneAgent,
    NotReached,
    End(EndProblem),
}

/// Why a rule cannot end like that.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndProblem {
    Past,
    TooFar,
    Task,
}

impl LimitRefused {
    pub fn code(self) -> &'static str {
        match self {
            Self::ByHand => "limit.by_hand",
            Self::Number(_) => "limit.number",
            Self::OfOneAgent => "limit.one_agent",
            Self::NotReached => "limit.not_reached",
            Self::End(_) => "rule.end",
        }
    }

    pub fn message(self) -> String {
        match self {
            Self::ByHand => "only the Human sets limits and ends rules".into(),
            Self::Number(kind) => format!("\"{}\" can be {} at most", kind.title(), kind.most()),
            Self::OfOneAgent => "how many agents work at once cannot be set for one agent".into(),
            Self::NotReached => "this agent does not wait at that limit".into(),
            Self::End(EndProblem::Past) => "the end of this rule is in the past".into(),
            Self::End(EndProblem::TooFar) => "the end of this rule is more than a year away".into(),
            Self::End(EndProblem::Task) => "the task that ends this rule is not open here".into(),
        }
    }

    pub fn why(self) -> &'static str {
        match self {
            Self::ByHand => "an agent could take away what holds it back",
            Self::Number(_) => "a larger number would limit nothing",
            Self::OfOneAgent => "one agent is always one",
            Self::NotReached => "it went on meanwhile, or the limit changed",
            Self::End(EndProblem::Past | EndProblem::TooFar) => {
                "a rule with an end must end at a time that comes"
            }
            Self::End(EndProblem::Task) => "the rule would end at once, or never",
        }
    }

    pub fn fix(self) -> &'static str {
        match self {
            Self::ByHand => "use `murmur limit` in a terminal, the window or the page",
            Self::Number(_) => "choose a smaller number, or `off`",
            Self::OfOneAgent => "set it for the room or for all rooms",
            Self::NotReached => "look with `murmur limit`",
            Self::End(EndProblem::Past | EndProblem::TooFar) => "choose a later or an earlier end",
            Self::End(EndProblem::Task) => "choose an open task from `murmur tasks`, or a time",
        }
    }
}

impl std::fmt::Display for LimitRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for LimitRefused {}
