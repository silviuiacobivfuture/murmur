//! What can go wrong with the default password and PIN of a machine.

use std::fmt;

use murmur_core::Diagnostic;

/// The text says which of the two, or names a room.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultsError {
    NotSet(&'static str),
    OldNeeded(&'static str),
    /// The PIN of this room shows the Human there.
    OtherRoom(String),
}

impl fmt::Display for DefaultsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSet(what) => write!(f, "this machine has no default {what}"),
            Self::OldNeeded(what) => write!(f, "the default {what} stays as it is"),
            Self::OtherRoom(room) => {
                write!(
                    f,
                    "the first default is set while you are in the room {room}"
                )
            }
        }
    }
}

impl std::error::Error for DefaultsError {}

impl Diagnostic for DefaultsError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotSet(_) => "defaults.not_set",
            Self::OldNeeded(_) => "defaults.old_needed",
            Self::OtherRoom(_) => "defaults.other_room",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotSet(_) => "it was never set, or was removed",
            Self::OldNeeded(_) => {
                "changing or removing it needs the one of now, so that no program can do it"
            }
            Self::OtherRoom(_) => "its PIN shows that it is you, and any program can create a room",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NotSet(_) => "type one for this room, or set the default with `murmur defaults`",
            Self::OldNeeded(_) => "enter the one of now as well",
            Self::OtherRoom(_) => "open that room, or add `--room` with its name to the command",
        }
        .into()
    }
}
