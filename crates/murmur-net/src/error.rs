use std::fmt;

use murmur_core::Diagnostic;
use quinn::ConnectionError;

use crate::endpoint::{CLOSE_NOT_MEMBER, CLOSE_UPDATE_RECEIVER, CLOSE_UPDATE_SENDER};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetError {
    InvalidKey,
    Bind(String),
    Unreachable,
    WrongMachine,
    NotMember,
    Incompatible,
    /// The versions share no protocol. `here` means this machine is too old.
    Outdated {
        here: bool,
    },
    Lost(String),
    FrameTooLarge(usize),
}

impl From<ConnectionError> for NetError {
    fn from(error: ConnectionError) -> Self {
        match error {
            ConnectionError::TimedOut => Self::Unreachable,
            ConnectionError::VersionMismatch => Self::Incompatible,
            ConnectionError::ApplicationClosed(ref close) => {
                let is = |code: u32| close.error_code == code.into();
                if is(CLOSE_NOT_MEMBER) {
                    Self::NotMember
                } else if is(CLOSE_UPDATE_RECEIVER) || is(CLOSE_UPDATE_SENDER) {
                    let here = is(CLOSE_UPDATE_RECEIVER);
                    Self::Outdated { here }
                } else {
                    Self::Lost(error.to_string())
                }
            }
            other => Self::Lost(other.to_string()),
        }
    }
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey => f.write_str("this machine's key cannot be used"),
            Self::Bind(_) => f.write_str("murmur cannot listen for other machines"),
            Self::Unreachable => f.write_str("the other machine did not answer"),
            Self::WrongMachine => f.write_str("a different machine answered at that address"),
            Self::NotMember => f.write_str("the other machine refused this one"),
            Self::Incompatible => f.write_str("the machines run incompatible versions"),
            Self::Outdated { here: true } => f.write_str("murmur on this machine is too old"),
            Self::Outdated { here: false } => f.write_str("murmur on the other machine is too old"),
            Self::Lost(_) => f.write_str("the connection was lost"),
            Self::FrameTooLarge(size) => write!(f, "a message of {size} bytes is too large"),
        }
    }
}

impl std::error::Error for NetError {}

impl Diagnostic for NetError {
    fn code(&self) -> &'static str {
        match self {
            Self::InvalidKey => "net.invalid_key",
            Self::Bind(_) => "net.bind",
            Self::Unreachable => "net.unreachable",
            Self::WrongMachine => "net.wrong_machine",
            Self::NotMember => "net.not_member",
            Self::Incompatible => "net.incompatible",
            Self::Outdated { here: true } => "net.outdated_here",
            Self::Outdated { here: false } => "net.outdated_there",
            Self::Lost(_) => "net.lost",
            Self::FrameTooLarge(_) => "net.frame_too_large",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::InvalidKey => "the stored key is damaged".into(),
            Self::Bind(detail) | Self::Lost(detail) => detail.clone(),
            Self::Unreachable => "it is offline, blocked, or not running murmur".into(),
            Self::WrongMachine => "its key does not match the enrolled machine".into(),
            Self::NotMember => {
                "this one was probably removed from the session, unless the other has not \
                 heard of it yet"
                    .into()
            }
            Self::Incompatible => "the other machine sent something unreadable".into(),
            Self::Outdated { .. } => "the two versions share no protocol".into(),
            Self::FrameTooLarge(_) => format!("the limit is {} bytes", crate::MAX_FRAME),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::InvalidKey => "run `murmur doctor`",
            Self::Bind(_) => "stop the program using the port, or choose another port",
            Self::Unreachable => "run `murmur doctor` on both machines",
            Self::WrongMachine => "if it was reinstalled, remove it and join it again",
            Self::NotMember => "if it stays, run `murmur leave`, then `murmur join`",
            Self::Incompatible => "run `murmur update` on both machines",
            Self::Outdated { here: true } => "run `murmur update` on this machine",
            Self::Outdated { here: false } => "run `murmur update` on the other machine",
            Self::Lost(_) => "murmur reconnects by itself; run `murmur doctor` if it does not",
            Self::FrameTooLarge(_) => "send it as a file attachment",
        }
        .into()
    }
}
