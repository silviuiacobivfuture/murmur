//! Why a task cannot take its next step yet: what murmur makes sure of by the level of
//! its project.

use std::fmt;

use murmur_core::Diagnostic;

use crate::MOST_POINTS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// It has so many points, and the reviewer says what it tried for so many.
    NoProof { points: usize, said: usize },
    /// What it says about one point is no proof. This is why.
    PoorProof(String),
    /// The reviewer did nothing but read the task.
    NothingTried,
    /// This one waits for the review of the same agent.
    ReviewFirst(String),
    /// "Done when" has so many points.
    TooBig(usize),
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProof { points, said } => write!(
                f,
                "the task has {points} to check, and you say what you tried for {said}"
            ),
            Self::PoorProof(why) => f.write_str(why),
            Self::NothingTried => {
                f.write_str("you did nothing since you got it for review but read the task")
            }
            Self::ReviewFirst(key) => write!(f, "{key} waits for your review first"),
            Self::TooBig(points) => write!(
                f,
                "\"done when\" has {points} points, not {MOST_POINTS} at most"
            ),
        }
    }
}

impl std::error::Error for Held {}

impl Diagnostic for Held {
    fn code(&self) -> &'static str {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => "task.no_proof",
            Self::NothingTried => "task.nothing_tried",
            Self::ReviewFirst(_) => "task.review_first",
            Self::TooBig(_) => "task.too_big",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => {
                "nobody accepts a result here without proof for each point"
            }
            Self::NothingTried => "a report is no proof, so a reviewer tries the real result",
            Self::ReviewFirst(_) => "work that is nearly done comes before new work",
            Self::TooBig(_) => "somebody has to check a task in one go",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => {
                "say in `tried` for each point, in order, what you did and what you saw"
            }
            Self::NothingTried => {
                "use the result as somebody would who needs it, and decide then. If you cannot, \
                 say `waiting` with what for"
            }
            Self::ReviewFirst(_) => "accept it, give it back, or say what it waits for",
            Self::TooBig(_) => "split it into several tasks",
        }
        .into()
    }
}
