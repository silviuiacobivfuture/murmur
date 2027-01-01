//! Changes as lines, for `murmur watch` without a terminal.

use std::collections::BTreeMap;

use murmur_proto::{Activity, Event, Item, Status};

use super::{
    agents::title,
    files::{percent, transfer_name},
    messages::{Names, is_visible, preview, summary},
};
use crate::{
    ids::short,
    look::{Look, agent_state, machine_state},
    text::clean,
};

/// What each machine and agent was last reported as.
#[derive(Default)]
pub struct Seen {
    states: BTreeMap<String, String>,
    newest: Option<murmur_core::Timestamp>,
}

impl Seen {
    /// Lines for every state that is new or different. The first call only
    /// learns the states.
    pub fn status(&mut self, look: &Look, status: &Status) -> Vec<String> {
        let mut now = BTreeMap::new();
        for machine in &status.machines {
            now.insert(
                machine.name.to_string(),
                machine_state(machine).1.to_owned(),
            );
            for agent in &machine.agents {
                let address = format!("{}@{}", agent.name, machine.name);
                let mut state = agent_state(machine, agent).1.to_owned();
                if !agent.activity.is_empty() {
                    state += &format!(": {}", clean(&agent.activity));
                }
                let name = title(agent);
                let shown = if name == agent.name.as_str() {
                    address
                } else {
                    format!("{name} ({address})")
                };
                now.insert(shown, state);
            }
        }
        let first = self.states.is_empty();
        let mut lines = Vec::new();
        for (name, state) in &now {
            if !first && self.states.get(name) != Some(state) {
                lines.push(stamp(look, look.now, &format!("{name} is {state}")));
            }
        }
        for name in self.states.keys().filter(|name| !now.contains_key(*name)) {
            lines.push(stamp(look, look.now, &format!("{name} is gone")));
        }
        self.states = now;
        lines
    }

    /// Lines for entries that were not there before, oldest first.
    pub fn history(&mut self, look: &Look, names: &Names, items: &[Item]) -> Vec<String> {
        let before = self.newest;
        self.newest = items.iter().map(|item| item.timestamp).max().max(before);
        let Some(before) = before else {
            return Vec::new();
        };
        items
            .iter()
            .rev()
            .filter(|item| item.timestamp > before && is_visible(item))
            .map(|item| {
                let mut text = summary(names, item);
                if let Some((_, word, _)) = names.state(item) {
                    text += &format!(" [{word}]");
                }
                let content = preview(&item.event);
                if !content.is_empty() {
                    text += &format!(": {content}");
                }
                stamp(look, item.timestamp.millis, &text)
            })
            .collect()
    }
}

pub fn activity(look: &Look, activity: &Activity) -> Option<String> {
    let text = match activity {
        Activity::StatusChanged
        | Activity::HistoryChanged
        | Activity::ContinuePaste
        | Activity::OpenSsh { .. }
        | Activity::Sound { .. } => {
            return None;
        }
        Activity::ApprovalNeeded(item) => format!(
            "{} {}: {}",
            match item.event {
                Event::Question(_) => "an agent asks you",
                _ => "approval needed for",
            },
            short(item.id),
            preview(&item.event)
        ),
        Activity::Moved(transfer) => {
            let state = if transfer.failed {
                "failed".into()
            } else if transfer.done >= transfer.total {
                "complete".into()
            } else {
                format!("{}%", percent(transfer))
            };
            format!(
                "{} with {}: {state}",
                transfer_name(transfer),
                transfer.machine
            )
        }
        Activity::Problem(failure) => format!(
            "error[{}]: {}; fix: {}",
            clean(&failure.code),
            clean(&failure.message),
            clean(&failure.fix)
        ),
    };
    Some(stamp(look, look.now, &text))
}

fn stamp(look: &Look, millis: u64, text: &str) -> String {
    format!("{}  {text}", look.time(millis))
}
