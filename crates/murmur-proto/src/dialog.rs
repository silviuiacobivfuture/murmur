//! What Claude Code itself asks its user, answered from any screen: questions
//! with choices, and whether it may use a tool.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::EntryId;

/// What Claude Code accepts, with some room.
pub const MAX_CHOICES: usize = 16;
/// Choices to pick from in one question.
pub const MAX_OFFERS: usize = 32;
/// The longest text of an answer or a note.
pub const MAX_PICK: usize = 16 * 1024;
/// A dialog that is larger as a whole stays in the terminal. It is never cut.
pub const MAX_DIALOG: usize = 128 * 1024;
/// What a tool is about to do is cut to this, and says so.
pub const MAX_DETAIL: usize = 32 * 1024;

/// Open until its machine writes `Event::DialogClosed`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dialog {
    /// An agent on the machine that wrote the entry.
    pub from: Label,
    pub ask: Ask,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ask {
    /// Every one of them needs an answer.
    Questions(Vec<Choice>),
    Permission(Permission),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    pub text: String,
    /// One or two words that stand for the question.
    pub header: String,
    pub options: Vec<Offer>,
    /// Whether more than one may be picked.
    pub several: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    pub label: String,
    pub description: String,
}

/// Whether an orchestrator that murmur started may use a tool, once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Permission {
    pub tool: String,
    /// What it is about to do, such as the whole command.
    pub detail: String,
    /// `detail` does not show everything. Screens must say so.
    pub is_cut: bool,
}

/// The Human's answer. The first valid one that reaches the asking machine counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DialogReply {
    /// One for each of the questions, in their order.
    Picks(Vec<Pick>),
    Allow(bool),
}

/// The answer to one question: choices, an answer of one's own, or both if
/// several may be picked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pick {
    /// Places in `Choice::options`.
    pub options: Vec<u8>,
    pub other: String,
    pub notes: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Closed {
    /// Claude got this `DialogAnswer`. If there are others, they came too late.
    Murmur(EntryId),
    /// Answered in the terminal. What was said there stays there.
    Terminal,
    /// The turn or the instance ended first.
    Cancelled,
    /// Nobody allowed it in time, so it was denied.
    Expired,
}
