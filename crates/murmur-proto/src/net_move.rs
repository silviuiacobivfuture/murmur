//! Moving a room to another net: what it would do, and how far it is. The words are for all
//! screens, and the page has a copy.

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Failure, NetCondition};

/// What becomes of a machine if a room moves.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveFate {
    /// murmur switches it to the other net.
    Moves,
    IsThere,
    /// The Human leaves it where it is.
    Stays,
    /// The Human took it off that net.
    TakenOff,
    NotSignedIn,
    Off,
    /// See `NetCondition::NotTold`.
    NotTold,
    /// See `NetCondition::Silent`.
    Silent,
    /// See `NetCondition::Unclear`.
    Unclear,
    /// It belongs to another Human.
    NotYours,
}

impl MoveFate {
    /// Whether it is in the room afterwards.
    pub fn comes(self) -> bool {
        matches!(self, Self::Moves | Self::IsThere)
    }

    pub fn words(self) -> &'static str {
        match self {
            Self::Moves => "moves",
            Self::IsThere => "is there already",
            Self::Stays => "stays, because you left it out",
            Self::TakenOff => "cannot come: you took it off that net",
            Self::NotSignedIn => "cannot come: it is not signed in to that net",
            Self::Off => "cannot be asked: it is off, or on another net",
            Self::NotTold => "unknown: its Tailscale tells murmur nothing",
            Self::Silent => "unknown: it did not say its nets yet",
            Self::Unclear => "unknown: two nets have the same name there",
            Self::NotYours => "murmur cannot move it: it belongs to somebody else",
        }
    }

    /// What the Human can do, so that it comes too.
    pub fn about(self, net: &Label) -> Option<String> {
        Some(match self {
            Self::Moves | Self::IsThere | Self::Stays => return None,
            Self::TakenOff => "Let it work on that net first, in the list of nets.".into(),
            Self::NotSignedIn => {
                "Run `tailscale login` on it first. Or switch it later, after you signed in.".into()
            }
            Self::Off => format!(
                "If it is off, switch it on first. Or run `murmur net move {net}` on it later."
            ),
            Self::NotTold => NetCondition::NotTold.about()?.into(),
            Self::Silent => NetCondition::Silent.about()?.into(),
            Self::Unclear => NetCondition::Unclear.about()?.into(),
            Self::NotYours => {
                "Ask its owner to sign in to that net, and to switch to it after the move.".into()
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveMachine {
    pub name: Label,
    pub is_this: bool,
    /// Whose it is, if it belongs to somebody else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub human: Option<Label>,
    /// Its agents in this room.
    pub agents: Vec<Label>,
    pub fate: MoveFate,
    /// Its other rooms, which it cannot reach from the new net.
    pub loses: Vec<Label>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<u64>,
}

/// What a move would do. Nothing changed yet. Answers `LoginAsk::NetPreview`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MovePreview {
    pub room: Label,
    /// As `NetChange::MoveRoom` wants it.
    pub id: String,
    pub from: Option<Label>,
    pub to: Label,
    pub machines: Vec<MoveMachine>,
    /// Why it cannot begin here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<Failure>,
    /// Stands for all of this, so that the second yes is about what was shown.
    pub mark: String,
}

impl MovePreview {
    /// What the Human should read before the second yes.
    pub fn warnings(&self) -> Vec<String> {
        let mut lines = vec![
            "All connections of the machines that move end for a moment, also SSH, remote \
             desktops and the page."
                .to_owned(),
        ];
        let to = &self.to;
        if self.machines.iter().any(|one| !one.loses.is_empty()) {
            lines.push(format!(
                "A machine uses one net at a time. On {to}, it cannot reach its rooms on other \
                 nets."
            ));
        }
        let left = self.machines.iter().filter(|one| !one.fate.comes()).count();
        if left > 0 {
            let machines = match left {
                1 => "1 machine does".to_owned(),
                _ => format!("{left} machines do"),
            };
            lines.push(format!(
                "{machines} not come. Agents there get nothing from this room until they are on \
                 {to} too."
            ));
        }
        if self.machines.len() > 1 && self.machines.len() - left < 2 {
            lines.push("This machine is then alone in the room.".into());
        }
        lines
    }
}

/// How far a machine is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MoveState {
    /// It switches, and goes back by itself if this machine does not reach it until then.
    Moving {
        until: u64,
    },
    There,
    /// It was not reached there in time.
    WentBack,
    Refused(Failure),
    /// It was not asked.
    Left(MoveFate),
}

impl MoveState {
    pub fn words(&self) -> String {
        match self {
            Self::Moving { .. } => "moves now".into(),
            Self::There => "is there".into(),
            Self::WentBack => "did not come in time, and went back".into(),
            Self::Refused(failure) => format!("did not move: {}", failure.message),
            Self::Left(MoveFate::IsThere) => "was there already".into(),
            Self::Left(fate) => fate.words().into(),
        }
    }

    /// What to do so that it comes too.
    pub fn about(&self, net: &Label) -> Option<String> {
        match self {
            Self::Moving { .. } | Self::There => None,
            Self::WentBack => Some(format!("Run `murmur net use {net}` on it to try again.")),
            Self::Refused(failure) => Some(format!("To fix it, {}.", failure.fix)),
            Self::Left(fate) => fate.about(net),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveStep {
    pub name: Label,
    pub is_this: bool,
    pub state: MoveState,
}

/// A move of a room that began on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomMove {
    pub room: Label,
    pub to: Label,
    /// When it began, in Unix milliseconds.
    pub at: u64,
    pub machines: Vec<MoveStep>,
    /// Nothing more happens by itself.
    pub is_over: bool,
    /// Where it can go back to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Label>,
}

impl RoomMove {
    pub fn title(&self) -> String {
        let Self { room, to, .. } = self;
        match self.is_over {
            true => format!("The room {room} moved to {to}"),
            false => format!("The room {room} moves to {to}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(name: &str, fate: MoveFate, loses: &[&str]) -> MoveMachine {
        MoveMachine {
            name: name.parse().unwrap(),
            is_this: name == "desk",
            human: None,
            agents: Vec::new(),
            fate,
            loses: loses.iter().map(|name| name.parse().unwrap()).collect(),
            seen: None,
        }
    }

    fn preview(machines: Vec<MoveMachine>) -> MovePreview {
        MovePreview {
            room: "shop".parse().unwrap(),
            id: "07".into(),
            from: Some("home".parse().unwrap()),
            to: "work".parse().unwrap(),
            machines,
            blocked: None,
            mark: "m".into(),
        }
    }

    #[test]
    fn the_preview_says_what_is_lost() {
        let all = preview(vec![
            machine("desk", MoveFate::Moves, &[]),
            machine("laptop", MoveFate::IsThere, &[]),
        ]);
        assert_eq!(all.warnings().len(), 1, "only the cut");
        let some = preview(vec![
            machine("desk", MoveFate::Moves, &["api"]),
            machine("laptop", MoveFate::Off, &[]),
        ]);
        let warnings = some.warnings().join("\n");
        for words in ["one net at a time", "1 machine does not come", "alone"] {
            assert!(warnings.contains(words), "{words}: {warnings}");
        }
    }

    #[test]
    fn each_state_that_is_no_success_says_what_to_do() {
        use MoveFate::*;
        let net = "work".parse().unwrap();
        for fate in [
            TakenOff,
            NotSignedIn,
            Off,
            NotTold,
            Silent,
            Unclear,
            NotYours,
        ] {
            assert!(!fate.comes() && fate.about(&net).is_some(), "{fate:?}");
        }
        for fate in [Moves, IsThere, Stays] {
            assert!(fate.about(&net).is_none(), "{fate:?}");
        }
        assert!(MoveState::WentBack.about(&net).is_some());
    }
}
