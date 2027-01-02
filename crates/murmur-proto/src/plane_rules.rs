//! How murmur uses each part of a task in Plane, the same way each time. Agents read it with
//! the tool `room`, and the guide has the same table, which a test compares.

/// A part of a task in Plane.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanePart {
    State,
    Parent,
    AgentLabel,
    GoalLabel,
    ReviewLabel,
    TargetDate,
    Module,
    Priority,
    StartDate,
}

impl PlanePart {
    pub const ALL: [Self; 9] = [
        Self::State,
        Self::Parent,
        Self::AgentLabel,
        Self::GoalLabel,
        Self::ReviewLabel,
        Self::TargetDate,
        Self::Module,
        Self::Priority,
        Self::StartDate,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::State => "State",
            Self::Parent => "Parent",
            Self::AgentLabel => "Label of an agent",
            Self::GoalLabel => "Label of a goal",
            Self::ReviewLabel => "Label `murmur review`",
            Self::TargetDate => "Target date",
            Self::Module => "Module",
            Self::Priority => "Priority",
            Self::StartDate => "Start date",
        }
    }

    /// What it always means, in one sentence.
    pub fn meaning(self) -> &'static str {
        match self {
            Self::State => "Where the task is now. A state that the checks skip is never set.",
            Self::Parent => "The goal that the task is a part of.",
            Self::AgentLabel => "The agent that works on the task.",
            Self::GoalLabel => "The task is a goal, with tasks of its own.",
            Self::ReviewLabel => "The task is in review, and the project has no state for that.",
            Self::TargetDate => "The last day for the task.",
            Self::Module => "Tasks that belong together for you.",
            Self::Priority => "How important the task is to you.",
            Self::StartDate => "The day when you want the work to start.",
        }
    }

    /// Whether murmur writes it. The others are only the Human's, in Plane.
    pub fn is_by_murmur(self) -> bool {
        match self {
            Self::State
            | Self::Parent
            | Self::AgentLabel
            | Self::GoalLabel
            | Self::ReviewLabel
            | Self::TargetDate => true,
            Self::Module | Self::Priority | Self::StartDate => false,
        }
    }
}

/// For an agent, which reaches Plane only through murmur's tools.
pub fn plane_for_agents() -> &'static str {
    "In Plane, murmur sets the state, the parent, its own labels and the target date. It takes them \
     from `task_move`, `part_of`, `task_give` and `due`, so use these each time. Modules, \
     priorities and start dates are the Human's: if one is missing or wrong, tell them."
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_guide_has_the_same_table() {
        let guide = include_str!("../../../docs/guide/plane.md");
        for part in PlanePart::ALL {
            let who = match part.is_by_murmur() {
                true => "murmur",
                false => "You, in Plane",
            };
            let line = format!("| {} | {} | {who} |", part.word(), part.meaning());
            assert!(guide.contains(&line), "{line}");
        }
    }
}
