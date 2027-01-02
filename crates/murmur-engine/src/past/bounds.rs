//! What the history says of limits, and of rules that end by themselves.

use murmur_proto::{Change, LimitOf};

use crate::Engine;

impl Engine {
    pub(super) fn bound_words(&self, change: &Change) -> String {
        match change {
            Change::Timed { .. } => {
                format!("{}, with an end", self.change_words(&change.plain()))
            }
            Change::TimedOver { .. } => "a rule ended by itself".into(),
            Change::TimedSeen { .. } => "you know that a rule ends".into(),
            Change::FirstLevel { level } => format!("checks of new projects: {}", level.words()),
            Change::StartModel { tune } => format!("agents start with {}", tune.words()),
            Change::Limit { of, limits, .. } => {
                let of = match of {
                    LimitOf::Agent(agent) => self.past_agent(agent),
                    LimitOf::Room => "this room".into(),
                    LimitOf::All => "all rooms".into(),
                };
                match limits.is_empty() {
                    true => format!("no limits for {of}"),
                    false => format!("limits for {of}: {}", limits.lines().join(", ")),
                }
            }
            Change::GoOn { agent, limit, .. } => format!(
                "{} goes on once after the limit \"{}\"",
                self.past_agent(agent),
                limit.title()
            ),
            _ => String::new(),
        }
    }
}
