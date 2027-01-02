//! What can go wrong with the list of nets, and with moving a room.

use std::fmt;

use murmur_core::{Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetsError {
    /// No machine of the Human is signed in to it any more.
    NotSeen(String),
    /// Something changed since the preview.
    PreviewOld,
    /// This machine does not come, so nobody could confirm the others.
    Elsewhere(Label),
    AlreadyThere(Label),
    Moving,
    /// Nothing moved from here, or it went back already.
    NothingToTakeBack,
}

impl fmt::Display for NetsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSeen(net) => write!(f, "none of your machines is signed in to {net} now"),
            Self::PreviewOld => f.write_str("something changed since you saw what the move does"),
            Self::Elsewhere(net) => write!(f, "this machine does not come along to {net}"),
            Self::AlreadyThere(net) => write!(f, "the room and its machines are on {net} already"),
            Self::Moving => f.write_str("a room moves already"),
            Self::NothingToTakeBack => f.write_str("there is no move to take back"),
        }
    }
}

impl std::error::Error for NetsError {}

impl Diagnostic for NetsError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotSeen(_) => "net.not_seen",
            Self::PreviewOld => "net.preview_old",
            Self::Elsewhere(_) => "net.start_elsewhere",
            Self::AlreadyThere(_) => "net.already_there",
            Self::Moving => "net.moving",
            Self::NothingToTakeBack => "net.nothing_to_take_back",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotSeen(_) => "a net is added only if a machine really is in it",
            Self::PreviewOld => "you said yes to something else than what would happen now",
            Self::Elsewhere(_) => {
                "it has to reach the other machines there, or they go back by themselves"
            }
            Self::AlreadyThere(_) => "nothing is left to move",
            Self::Moving => "murmur moves one room after the other",
            Self::NothingToTakeBack => {
                "only the last move that began on this machine can be taken back, once"
            }
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NotSeen(_) => "run `tailscale login` on one of them, then try again",
            Self::PreviewOld => "look at it again, then decide",
            Self::Elsewhere(_) => {
                "sign in to that net here, or begin the move on a machine that is signed in to it"
            }
            Self::AlreadyThere(_) => "run `murmur net` to see each machine",
            Self::Moving => "wait for at most 3 minutes, then try again",
            Self::NothingToTakeBack => "run `murmur net move` with the net that you want",
        }
        .into()
    }
}

impl From<NetsError> for crate::DaemonError {
    fn from(error: NetsError) -> Self {
        Self::Own(super::OwnError::Nets(error))
    }
}
