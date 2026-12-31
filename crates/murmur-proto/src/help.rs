//! Claude helps the Human to write a text for agents. It gets the text, the wish, and
//! only the facts that the Human ticked. It answers with a whole new text, which
//! nobody saves but the Human.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::ContextOf;

/// Of one wish, in characters.
pub const MAX_HELP_WISH: usize = 2_000;
/// Earlier turns of one conversation that Claude gets. Older ones are left out.
pub const MAX_HELP_TURNS: usize = 10;
/// The longest that Claude may take. Looking at a folder takes longer than writing.
pub const HELP_SECONDS: u64 = 180;

/// One turn that is over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpTurn {
    pub wish: String,
    /// What Claude proposed.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpAsk {
    /// Chosen by the client, for `ContextAsk::StopHelp`.
    pub id: String,
    pub of: ContextOf,
    /// As it is in the editor, saved or not.
    pub text: String,
    /// What the Human wants, in their words.
    pub wish: String,
    /// The conversation until now, the oldest first. murmur keeps none of it.
    #[serde(default)]
    pub turns: Vec<HelpTurn>,
    /// Also give what murmur knows: the room, its agents, their roles and projects.
    #[serde(default)]
    pub facts: bool,
    /// Also let Claude read the folder of the agent. Only for the text of an agent.
    #[serde(default)]
    pub folder: bool,
}

/// Answers `ContextAsk::Help`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpText {
    /// The whole text that Claude proposes.
    pub text: String,
    /// What it changed, or what it wants to know, in the language of the wish.
    pub note: String,
    /// Where Claude ran.
    pub machine: Label,
}

/// What another machine of the Human gets to run Claude there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerHelp {
    pub ask: HelpAsk,
    /// What murmur knows, if the Human ticked it, as the first machine sees it.
    #[serde(default)]
    pub facts: Option<serde_json::Value>,
}
