//! What can go wrong with the one password and the group of the Human's machines.

mod nets;

use std::fmt;

use murmur_core::{Diagnostic, Label};

pub use self::nets::NetsError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnError {
    /// There is none yet, for example for somebody who was only invited.
    NoPassword,
    OldNeeded,
    Common,
    /// That was the password of a room from before there was one for all. `now` is the
    /// room whose password counts.
    OfRoom {
        room: Label,
        now: Option<Label>,
    },
    /// It changed elsewhere, and only somebody who types it here can say so.
    Behind,
    NobodyThere,
    AlreadyThere,
    OtherPassword,
    NotInRoom,
    AlreadyForgotten,
    Nets(NetsError),
}

impl From<NetsError> for OwnError {
    fn from(error: NetsError) -> Self {
        Self::Nets(error)
    }
}

impl fmt::Display for OwnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPassword => f.write_str("murmur has no password yet"),
            Self::OldNeeded => f.write_str("the murmur password stays as it is"),
            Self::Common => f.write_str("this password is too easy to guess"),
            Self::OfRoom { room, .. } => {
                write!(f, "that was the password of the room {room}")
            }
            Self::Behind => f.write_str("that machine does not know the new password yet"),
            Self::NobodyThere => f.write_str("nobody can log in through that machine"),
            Self::AlreadyThere => f.write_str("this machine is one of yours already"),
            Self::OtherPassword => f.write_str("that machine has another murmur password"),
            Self::NotInRoom => f.write_str("that machine is not in this room any more"),
            Self::AlreadyForgotten => f.write_str("several new passwords wait already"),
            Self::Nets(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for OwnError {}

impl Diagnostic for OwnError {
    fn code(&self) -> &'static str {
        match self {
            Self::NoPassword => "password.none",
            Self::OldNeeded => "password.old_needed",
            Self::Common => "password.common",
            Self::OfRoom { .. } => "password.of_room",
            Self::Behind => "password.behind",
            Self::NobodyThere => "login.nobody_there",
            Self::AlreadyThere => "login.already_there",
            Self::OtherPassword => "login.other_password",
            Self::NotInRoom => "login.not_in_room",
            Self::AlreadyForgotten => "password.already_waits",
            Self::Nets(error) => error.code(),
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoPassword => "nobody chose one on this machine",
            Self::OldNeeded => "a change needs the one of now, so that no program can do it",
            Self::Common => "it is a common one, or made of the name of a room, a machine or yours",
            Self::OfRoom { now: Some(now), .. } => {
                return format!(
                    "there is one password for all of murmur now: the one of the room {now}"
                );
            }
            Self::OfRoom { now: None, .. } => "there is one password for all of murmur now",
            Self::Behind => "it changed while that machine was off",
            Self::NobodyThere => "murmur there has no password yet, or is older than this one",
            Self::AlreadyThere => "it has the same password as the others",
            Self::OtherPassword => "each of the two chose its password by itself",
            Self::NotInRoom => "it left it, or was removed",
            Self::AlreadyForgotten => "a new password counts a day after it was chosen",
            Self::Nets(error) => return error.why(),
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NoPassword => "run `murmur password` to choose one",
            Self::OldNeeded => {
                "enter the one of now as well, or run `murmur password forgot` if nobody knows it"
            }
            Self::Common => "use several unrelated words",
            Self::OfRoom { .. } => {
                "enter that one; if nobody knows it, run `murmur password forgot`"
            }
            Self::Behind => {
                "run `murmur login` on that machine, with the password from before it changed"
            }
            Self::NobodyThere => "run `murmur update` and `murmur status` on that machine",
            Self::AlreadyThere => "run `murmur login` to see your rooms",
            Self::OtherPassword => {
                "run `murmur login --through` with the address of one of the two on the other"
            }
            Self::NotInRoom => "run `murmur join` to see your rooms",
            Self::AlreadyForgotten => "run `murmur password stop`, then choose one again",
            Self::Nets(error) => return error.fix(),
        }
        .into()
    }
}
