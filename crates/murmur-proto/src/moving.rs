//! What a machine did by itself after an update of murmur, and what waits for the Human.
//! The steps are in `crates/murmur/src/moving_on`, and every screen shows these words.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::facts::{readable, readable_items};

/// In the order in which a machine does them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UpdateStep {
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
    /// Of each room. Until 0.8 the Human chose the lead, and since then murmur does.
    Lead,
}

impl UpdateStep {
    pub const ALL: [Self; 8] = [
        Self::Service,
        Self::DesktopPart,
        Self::Keys,
        Self::PressKeys,
        Self::Plugin,
        Self::Claudes,
        Self::Window,
        Self::Lead,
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
            Self::Lead => "Lead of the room",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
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
pub enum StepButton {
    /// `LocalAsk::Repair` on that machine.
    Again,
    /// Starts the agents of the step again, one after the other.
    StartAgents,
}

impl StepButton {
    pub fn words(self) -> &'static str {
        match self {
            Self::Again => "Try again",
            Self::StartAgents => "Start them again",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovedStep {
    pub step: UpdateStep,
    pub state: StepState,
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
    pub fn new(step: UpdateStep, state: StepState, said: impl Into<String>) -> Self {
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
        matches!(self.state, StepState::Waits | StepState::Failed)
    }

    pub fn button(&self) -> Option<StepButton> {
        match self.state {
            StepState::Failed => Some(StepButton::Again),
            StepState::Waits if !self.agents.is_empty() => Some(StepButton::StartAgents),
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

/// Whether this is a version from before 0.9. An unknown one is none.
pub fn is_before_0_9(version: &str) -> bool {
    let mut parts = version.split('.').map(|part| part.parse::<u32>().ok());
    matches!((parts.next(), parts.next()), (Some(Some(0)), Some(Some(minor))) if minor < 9)
}

/// What the Human must know before this machine goes back to the version `before`. 0.9 keeps
/// the keys of Plane in another place, and no copy where 0.8 looks. `None` if nothing ends.
pub fn plane_ends(rooms: &[String], before: Option<&str>) -> Option<String> {
    if rooms.is_empty() || before.is_some_and(|before| !is_before_0_9(before)) {
        return None;
    }
    let (rooms, which) = match rooms {
        [one] => (format!("The room {one} loses"), "that room"),
        all => (format!("The rooms {} lose", all.join(", ")), "each of them"),
    };
    Some(format!(
        "{rooms} the connection to Plane on this machine, since versions before 0.9 cannot read \
         the key. No task is lost. To connect it again, type the key of Plane again in {which}, \
         or update this machine again."
    ))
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
        assert_eq!(moved.steps[0].button(), Some(StepButton::Again));
    }

    #[test]
    fn a_way_back_names_the_rooms_that_lose_plane() {
        let rooms = ["home".to_owned(), "shop".to_owned()];
        for before in [Some("0.8.1"), Some("0.7.1"), None] {
            let said = plane_ends(&rooms, before).unwrap();
            assert!(said.contains("home, shop lose") && said.contains("type the key"));
        }
        assert!(
            plane_ends(&rooms[..1], None)
                .unwrap()
                .contains("home loses")
        );
        for before in ["0.9.0", "1.0.0", "0.10.2"] {
            assert_eq!(plane_ends(&rooms, Some(before)), None, "{before}");
        }
        assert_eq!(plane_ends(&[], Some("0.8.1")), None);
        assert!(!is_before_0_9("?") && !is_before_0_9(""));
    }

    #[test]
    fn only_what_waits_is_open_and_a_button_needs_something_to_do() {
        let of = |state| MovedStep::new(UpdateStep::Claudes, state, "said");
        for state in [StepState::Done, StepState::Kept, StepState::Login] {
            assert!(!of(state).is_open() && of(state).button().is_none());
        }
        let mut waits = of(StepState::Waits);
        assert!(waits.is_open() && waits.button().is_none());
        waits.agents.push("api".parse().unwrap());
        assert_eq!(waits.button(), Some(StepButton::StartAgents));
        assert!(Moved::default().in_short().is_none());
    }
}
