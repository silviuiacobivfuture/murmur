//! What the Human says about one check for one task: on, off, or passed once. It wins over
//! the checks of its project. A project that is Off stays free of all of them.

use serde::{Deserialize, Serialize};

use crate::{Check, FlowRules, RoomSettings, TaskInfo, TaskState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateSet {
    On,
    Off,
    /// Off until the task is past this check. Then it counts again.
    Once,
}

impl GateSet {
    pub const ALL: [Self; 3] = [Self::On, Self::Off, Self::Once];

    pub fn word(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Off => "Off",
            Self::Once => "Passed once",
        }
    }
}

/// One check of one task that is not as its project says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gate {
    pub check: Check,
    pub set: GateSet,
}

impl Check {
    /// Whether a task in this state is past this check, so that it cannot be passed any more.
    pub fn is_past(self, state: TaskState) -> bool {
        let is_closed = !state.is_open();
        match self {
            Self::Ready | Self::Order => {
                is_closed || matches!(state, TaskState::InWork | TaskState::Review)
            }
            Self::Program => is_closed || state == TaskState::Review,
            // They count until the end.
            Self::Review | Self::Proof | Self::Careful | Self::YouFinish | Self::Reminders => {
                is_closed
            }
        }
    }
}

impl FlowRules {
    /// The rules with what the Human said for one task.
    #[must_use]
    pub fn with(mut self, gates: &[Gate]) -> Self {
        if self.is_off() {
            return self;
        }
        for one in &mut self.checks {
            if let Some(gate) = gates.iter().find(|gate| gate.check == one.check) {
                one.on = gate.set == GateSet::On;
            }
        }
        self
    }
}

impl RoomSettings {
    /// What counts for one task.
    pub fn rules_at(&self, task: &TaskInfo) -> FlowRules {
        self.rules_of(&task.project).with(&task.place.gates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Finisher, Level, Preset};

    #[test]
    fn what_is_said_for_a_task_wins_over_its_project() {
        let rules = |preset| FlowRules::new(&Level::of(preset), Finisher::Reviewer, false);
        let gate = |check, set| Gate { check, set };
        let gates = [
            gate(Check::Review, GateSet::Once),
            gate(Check::YouFinish, GateSet::On),
            gate(Check::Program, GateSet::Off),
        ];
        let now = rules(Preset::Normal).with(&gates);
        assert!(!now.has(Check::Review) && now.has(Check::YouFinish));
        assert!(!now.has(Check::Program) && now.has(Check::Proof));
        // Agents are free there, and stay so.
        assert_eq!(rules(Preset::Off).with(&gates), rules(Preset::Off));
    }

    #[test]
    fn a_task_is_past_a_check_once_it_cannot_hold_it_any_more() {
        assert!(!Check::Order.is_past(TaskState::ToDo));
        assert!(Check::Order.is_past(TaskState::InWork));
        assert!(!Check::Program.is_past(TaskState::InWork));
        assert!(Check::Program.is_past(TaskState::Review));
        assert!(!Check::Review.is_past(TaskState::Review));
        for check in Check::ALL {
            assert!(check.is_past(TaskState::Done), "{check:?}");
        }
    }
}
