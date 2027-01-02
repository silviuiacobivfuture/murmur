//! What a machine did by itself after an update of murmur, and what waits for the Human.
//! The steps are in `crates/murmur/src/moving_on`, and every screen shows these words.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::facts::{readable, readable_items};

/// In the order in which a machine does them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveStep {
    /// The file that starts murmur at the login.
    Service,
    /// What shows boxes and notifications, which i3 starts only at the login.
    DesktopPart,
    Keys,
    /// The yes of macOS, without which copy and paste take two steps.
    PressKeys,
    Plugin,
    /// Each goes on with the plugin that it began with.
    Claudes,
    /// A window of murmur that was open.
    Window,
}

impl MoveStep {
    pub const ALL: [Self; 7] = [
        Self::Service,
        Self::DesktopPart,
        Self::Keys,
        Self::PressKeys,
        Self::Plugin,
        Self::Claudes,
        Self::Window,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Service => "Start with the computer",
            Self::DesktopPart => "Boxes and notifications",
            Self::Keys => "Keys",
            Self::PressKeys => "Keys of other programs",
            Self::Plugin => "Claude Code plugin",
            Self::Claudes => "Open Claudes",
            Self::Window => "Window of murmur",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveState {
    Done,
    /// The Human changed it themselves, so it stays as it is.
    Kept,
    /// It happens by itself at the next login on the desktop of that machine.
    Login,
    /// Only the Human can do it.
    Waits,
    /// murmur tries it again by itself, and at once if the Human says so.
    Failed,
}

/// What one button does about a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveButton {
    /// `LocalAsk::Repair` on that machine.
    Again,
    /// Starts the agents of the step again, one after the other.
    StartAgents,
}

impl MoveButton {
    pub fn words(self) -> &'static str {
        match self {
            Self::Again => "Try again",
            Self::StartAgents => "Start them again",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedStep {
    pub step: MoveStep,
    pub state: MoveState,
    /// What happened, in one sentence.
    pub said: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub why: String,
    /// What to do. Empty if there is nothing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fix: String,
    /// The agents that murmur can start again for this.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub agents: Vec<Label>,
}

impl MovedStep {
    pub fn new(step: MoveStep, state: MoveState, said: impl Into<String>) -> Self {
        Self {
            step,
            state,
            said: said.into(),
            why: String::new(),
            fix: String::new(),
            agents: Vec::new(),
        }
    }

    pub fn because(self, why: impl Into<String>, fix: impl Into<String>) -> Self {
        Self {
            why: why.into(),
            fix: fix.into(),
            ..self
        }
    }

    /// Whether the Human has to do something, or can.
    pub fn is_open(&self) -> bool {
        matches!(self.state, MoveState::Waits | MoveState::Failed)
    }

    pub fn button(&self) -> Option<MoveButton> {
        match self.state {
            MoveState::Failed => Some(MoveButton::Again),
            MoveState::Waits if !self.agents.is_empty() => Some(MoveButton::StartAgents),
            _ => None,
        }
    }
}

/// Of the version that runs there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moved {
    pub version: String,
    /// The one before it, if that is known.
    #[serde(skip_serializing_if = "Option::is_none", deserialize_with = "readable")]
    pub before: Option<String>,
    /// A step that only a later version knows is left out.
    #[serde(deserialize_with = "readable_items")]
    pub steps: Vec<MovedStep>,
}

impl Moved {
    pub fn open(&self) -> impl Iterator<Item = &MovedStep> {
        self.steps.iter().filter(|step| step.is_open())
    }

    /// For one line beside the name of the machine. `None` if nothing waits.
    pub fn in_short(&self) -> Option<String> {
        let waits: Vec<_> = self.open().collect();
        match waits.as_slice() {
            [] => None,
            [one] => Some(one.said.clone()),
            all => Some(format!("{} things wait after the update", all.len())),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn a_step_of_a_later_version_is_left_out() {
        let said = r#"{"version":"1.0.0","before":7,"steps":[
            {"step":"moon","state":"done","said":"Landed"},
            {"step":"keys","state":"dreams","said":"x"},
            {"step":"plugin","state":"failed","said":"The plugin is old"}]}"#;
        let moved: Moved = serde_json::from_str(said).unwrap();
        assert_eq!((moved.before.as_ref(), moved.steps.len()), (None, 1));
        assert_eq!(moved.in_short().as_deref(), Some("The plugin is old"));
        assert_eq!(moved.steps[0].button(), Some(MoveButton::Again));
    }

    #[test]
    fn only_what_waits_is_open_and_a_button_needs_something_to_do() {
        let of = |state| MovedStep::new(MoveStep::Claudes, state, "said");
        for state in [MoveState::Done, MoveState::Kept, MoveState::Login] {
            assert!(!of(state).is_open() && of(state).button().is_none());
        }
        let mut waits = of(MoveState::Waits);
        assert!(waits.is_open() && waits.button().is_none());
        waits.agents.push("api".parse().unwrap());
        assert_eq!(waits.button(), Some(MoveButton::StartAgents));
        assert!(Moved::default().in_short().is_none());
    }
}
