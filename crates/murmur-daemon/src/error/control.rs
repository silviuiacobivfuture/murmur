//! What can go wrong when one machine is set from another one.

use std::fmt;

use murmur_core::Diagnostic;

/// Most name a machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlError {
    /// Nobody may ask for this from another machine.
    NotOffered,
    NotAllowed(String),
    NoPin,
    /// This other room has a PIN, and the Human did not say yes in it.
    OtherRoom(String),
    Away(String),
    /// Replacing a default password or PIN from afar.
    PasswordNeeded(String),
    /// Somebody else owns this room.
    NotYourRoom(String),
    /// The program was asked for another room of this machine.
    ChooseRoom(String),
    /// Nothing is tried here, or no longer.
    NoTrial,
    /// The network did not change yet.
    NotYet,
    /// Nobody confirmed the other network.
    WentBack(String, String),
    /// The daemon runs without the program around it.
    NoProgram,
    Busy,
    /// The program said nothing in time.
    Silent,
    Full,
    Unknown,
    /// This machine does not find the Claude session.
    NoClaude,
    /// No machine is surely the one that Moonlight shows.
    NoStream,
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOffered => f.write_str("another machine cannot do this"),
            Self::NotAllowed(name) => write!(f, "{name} takes no changes from other machines"),
            Self::NoPin => f.write_str("a machine is set from another one only with a PIN"),
            Self::OtherRoom(room) => write!(f, "the room {room} has a PIN of its own"),
            Self::Away(name) => write!(f, "{name} is offline"),
            Self::PasswordNeeded(name) => {
                write!(f, "{name} has a default password or PIN already")
            }
            Self::NotYourRoom(room) => write!(f, "the room {room} belongs to somebody else"),
            Self::ChooseRoom(room) => write!(f, "this is about another room, {room}"),
            Self::NoTrial => f.write_str("the machine tries no other network now"),
            Self::NotYet => f.write_str("the machine did not change its network yet"),
            Self::WentBack(name, net) => write!(f, "{name} did not stay on the net {net}"),
            Self::NoProgram => f.write_str("murmur cannot do this on that machine"),
            Self::Busy => f.write_str("that machine does something else for you now"),
            Self::Silent => f.write_str("the machine began, but did not say how it ended"),
            Self::Full => f.write_str("too many changes wait already"),
            Self::NoClaude => f.write_str("that Claude session is not there"),
            Self::Unknown => f.write_str("no such change waits"),
            Self::NoStream => f.write_str("murmur did not find the machine in the stream"),
        }
    }
}

impl std::error::Error for ControlError {}

impl Diagnostic for ControlError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotOffered => "control.not_offered",
            Self::NotAllowed(_) => "control.not_allowed",
            Self::NoPin => "control.no_pin",
            Self::OtherRoom(_) => "control.other_room",
            Self::Away(_) => "control.away",
            Self::PasswordNeeded(_) => "control.password_needed",
            Self::NotYourRoom(_) => "control.not_your_room",
            Self::ChooseRoom(_) => "control.choose_room",
            Self::NoTrial => "control.no_trial",
            Self::NotYet => "control.not_yet",
            Self::WentBack(..) => "control.went_back",
            Self::NoProgram => "control.no_program",
            Self::Busy => "control.busy",
            Self::Silent => "control.silent",
            Self::Full => "control.full",
            Self::Unknown => "control.unknown",
            Self::NoClaude => "control.no_claude",
            Self::NoStream => "stream.not_found",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotOffered => "a machine takes only its own settings from another one",
            Self::NotAllowed(_) => "you did not say yes for that machine yet, or took it back",
            Self::NoPin => "without a PIN, nothing shows that it is you and not a program",
            Self::OtherRoom(_) => "each room with a PIN has to agree to changes from afar",
            Self::Away(_) => "murmur keeps only harmless changes until a machine is back",
            Self::PasswordNeeded(_) => {
                "only your murmur password shows that you may replace it from afar"
            }
            Self::NotYourRoom(_) => "you do not know its password, so you cannot show it",
            Self::ChooseRoom(_) => "each room has its own PIN",
            Self::NoTrial => "it stays where it is, or went back already",
            Self::NotYet => "it changes a moment after its answer",
            Self::WentBack(..) => "no machine of yours reached it there in time",
            Self::NoProgram => "its background service was started in an unusual way",
            Self::Busy => "it does one thing after the other",
            Self::Silent => "it took too long",
            Self::Full => "a machine was away for a long time",
            Self::NoClaude => "it was closed, or is an agent of that room already",
            Self::Unknown => "it is done, was taken back or is too old",
            Self::NoStream => "no machine of yours is surely the one that Moonlight shows",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NotAllowed(name) => {
                return format!("run `murmur machines allow on --on {name}`");
            }
            Self::OtherRoom(room) => {
                return format!(
                    "run `murmur machines allow on --room {room}` on that machine, and then the \
                     same without --room"
                );
            }
            Self::ChooseRoom(room) => return format!("add `--room {room}`, without `--on`"),
            Self::NotOffered => "do it on that machine itself",
            Self::NoPin => "run `murmur pin set`",
            Self::Away(_) => "switch it on, then try again",
            Self::PasswordNeeded(_) => "give your murmur password as well",
            Self::NotYourRoom(_) => {
                "run `murmur invite` here, and `murmur accept` on the other machine"
            }
            Self::NoTrial => "run `murmur net` on that machine to see where it is",
            Self::NotYet => "wait a moment, then try again",
            Self::WentBack(..) => {
                "try again, and switch your other machines to that net soon after it"
            }
            Self::NoProgram => "run `murmur service enable` on that machine",
            Self::Busy => "wait a minute, then try again",
            Self::Silent => "run `murmur doctor` for that machine",
            Self::Full => "take some back: `murmur machines waiting`",
            Self::NoClaude => "run `murmur room agents` for that machine again",
            Self::Unknown => "run `murmur machines waiting` to see them",
            Self::NoStream => "press the keys for copy and paste of the program in the stream",
        }
        .into()
    }
}
