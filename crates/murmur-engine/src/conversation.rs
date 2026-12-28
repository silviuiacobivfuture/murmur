//! The history of one agent, for the view that shows only that.

use murmur_core::{Address, Timestamp};
use murmur_proto::Item;

use crate::{Engine, EngineError};

impl Engine {
    /// What this agent and the Human or other agents said to each other, newest
    /// first: messages, answers, questions and dialogs. Pages as in `history`.
    pub fn history_with(
        &self,
        agent: &Address,
        before: Option<Timestamp>,
        limit: usize,
    ) -> Result<Vec<Item>, EngineError> {
        let _ = (agent, before, limit);
        Err(EngineError::Unfinished)
    }
}
