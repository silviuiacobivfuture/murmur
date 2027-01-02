//! How murmur uses each part of a task in Plane, the same way each time. Agents read it with
//! the tool `room`, and the guide has the same table, which a test compares.

use serde::{Deserialize, Serialize};

use crate::{ProjectInfo, TaskState};

/// A part of a task in Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanePart {
    State,
    Parent,
    BlockedBy,
    Module,
    Priority,
    StartDate,
    TargetDate,
    Estimate,
    AgentLabel,
    GoalLabel,
    ReviewLabel,
}

impl PlanePart {
    pub const ALL: [Self; 11] = [
        Self::State,
        Self::Parent,
        Self::BlockedBy,
        Self::Module,
        Self::Priority,
        Self::StartDate,
        Self::TargetDate,
        Self::Estimate,
        Self::AgentLabel,
        Self::GoalLabel,
        Self::ReviewLabel,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Parent => "Parent",
            Self::BlockedBy => "Blocked by",
            Self::Module => "Module",
            Self::Priority => "Priority",
            Self::StartDate => "Start date",
            Self::TargetDate => "Due date",
            Self::Estimate => "Estimate",
            Self::AgentLabel => "Label of an agent",
            Self::GoalLabel => "Label of a goal",
            Self::ReviewLabel => "Label `murmur review`",
        }
    }

    /// What it always means, in one sentence.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::State => "Where the task is now. A state that the checks skip is never set.",
            Self::Parent => "The goal that the task is a part of.",
            Self::BlockedBy => "The tasks that must be done before this one.",
            Self::Module => "The goal, with all its tasks. It ends with the goal.",
            Self::Priority => "How important the task is. Urgent goes before high.",
            Self::StartDate => "The day when the work began.",
            Self::TargetDate => "The last day for the task.",
            Self::Estimate => "How long the work should take, on the scale of the project.",
            Self::AgentLabel => "The agent that works on the task.",
            Self::GoalLabel => "The task is a goal, with tasks of its own.",
            Self::ReviewLabel => "The task is in review, and the project has no state for that.",
        }
    }

    /// Where murmur takes it from. An agent never writes it itself.
    pub fn comes_from(self) -> &'static str {
        match self {
            Self::State | Self::ReviewLabel => "each step of the task",
            Self::Parent | Self::GoalLabel | Self::Module => "the goal in the plan",
            Self::BlockedBy => "the order in the plan",
            Self::Priority => "the priority in the plan",
            Self::StartDate => "the moment when the worker begins",
            Self::TargetDate => "the due date in the plan",
            Self::Estimate => "the expected time in the plan",
            Self::AgentLabel => "the agent that gets the task",
        }
    }
}

/// For an agent, which reaches Plane only through murmur's tools.
pub fn plane_for_agents() -> &'static str {
    "murmur writes all parts of a task in Plane itself: state, parent, blocked by, module, \
     priority, dates, estimate and labels. It takes them from `task_move`, `task_give`, and from \
     `part_of`, `after`, `priority`, `due` and `expected_minutes` of `task_new` and `task_plan`, so \
     use these each time. What the Human changes in Plane counts. Work on urgent tasks before \
     high ones, and on a task that is due soon before one that is due late."
}

fn listed<'a>(words: impl Iterator<Item = &'a str>) -> String {
    words.collect::<Vec<_>>().join(", ")
}

impl ProjectInfo {
    /// What a project in Plane does not have, in one sentence for each. Empty if it has all.
    pub fn plane_lacks(&self) -> Vec<String> {
        let mut words = Vec::new();
        if !self.off.is_empty() {
            let off = listed(self.off.iter().map(|part| part.word()));
            words.push(format!(
                "Turned off in Plane, so murmur leaves it out: {off}."
            ));
        }
        if !self.missing.is_empty() {
            let states = listed(self.missing.iter().map(|state: &TaskState| state.word()));
            words.push(format!(
                "Plane has no state for: {states}. No task can go there."
            ));
        }
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_has_the_same_table() {
        let guide = include_str!("../../../docs/guide/plane.md");
        for part in PlanePart::ALL {
            let (word, meaning) = (part.word(), part.meaning());
            let line = format!("| {word} | {meaning} | {} |", part.comes_from());
            assert!(guide.contains(&line), "{line}");
        }
    }
}
