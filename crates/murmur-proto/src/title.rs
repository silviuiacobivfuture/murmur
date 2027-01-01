//! The name of a Claude conversation, which follows the name of its agent.

use serde::{Deserialize, Serialize};

/// By a hook that can name its conversation. `Reply::Title`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitleAsk {
    pub claude_session: String,
}
