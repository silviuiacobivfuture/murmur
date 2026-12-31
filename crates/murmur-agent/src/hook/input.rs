//! What Claude Code tells a hook, and what the daemon hears of it.

use murmur_proto::{Request, TurnEnd};
use serde::Deserialize;
use serde_json::Value;

/// The fields murmur uses. Any event may carry a title, though Claude Code
/// documents it only for `SessionStart` and `UserPromptSubmit`.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub(crate) struct Input {
    pub(super) hook_event_name: String,
    pub(crate) session_id: String,
    pub(crate) session_title: Option<String>,
    pub(super) source: String,
    pub(crate) cwd: String,
    pub(super) reason: String,
    pub(crate) prompt: String,
    pub(crate) last_assistant_message: Option<String>,
    /// Only in a subagent.
    pub(crate) agent_id: String,
    pub(crate) agent_type: String,
    pub(crate) tool_name: String,
    pub(crate) tool_input: Value,
    pub(crate) tool_response: Value,
    pub(crate) transcript_path: Option<String>,
    // At the end of a turn. Taken in any form, since a hook that cannot read
    // its input does nothing at all.
    pub(crate) stop_hook_active: Value,
    pub(crate) background_tasks: Value,
    pub(crate) session_crons: Value,
    pub(super) error: Value,
}

impl Input {
    pub(crate) fn title(&self) -> Option<&str> {
        self.session_title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
    }

    pub(crate) fn turn(&self, working: bool, by_user: bool, activity: Option<String>) -> Request {
        Request::Turn {
            claude_session: self.session_id.clone(),
            working,
            by_user,
            activity,
            title: self.title().map(Into::into),
            answer: None,
            end: None,
        }
    }

    /// The end of a turn, with what Claude said last. The daemon passes that on
    /// only if the turn answers a message the Human sent through murmur.
    pub(crate) fn ended(&self, how: Option<TurnEnd>) -> Request {
        let mut turn = self.turn(false, false, Some(String::new()));
        if let Request::Turn { answer, end, .. } = &mut turn {
            answer.clone_from(&self.last_assistant_message);
            *end = how;
        }
        turn
    }

    /// The end of a turn that nobody planned.
    pub(super) fn broken(&self, said: &str, how: TurnEnd) -> Request {
        let mut turn = self.turn(false, false, Some(said.into()));
        if let Request::Turn { end, .. } = &mut turn {
            *end = Some(how);
        }
        turn
    }
}
