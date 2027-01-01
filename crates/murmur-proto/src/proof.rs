//! What only the Human may ask of another one of their machines, and how the machine
//! where they are shows that they are behind it.
//!
//! The other machine believes no word about that. It checks the PIN, or the password of
//! the room, against what it keeps itself. Neither of the two ever gets there: both
//! sides run the exchange of `murmur-pair`, bound to the exact bytes of the request.

use std::fmt;

use murmur_core::{Diagnostic, Label};
use serde::{Deserialize, Serialize};

use crate::{
    ControlReply, EntryId, GuestAnswer, GuestAsk, HelpText, PeerControl, PeerHelp, PeerOwn,
    PeerOwnAnswer, PeerSsh, PeerSshReply, StartAsk, StartFolders, StartReply,
};

/// Follows `PeerAsk::Proven`. Answered by a `ProofStep`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Opening {
    /// `PeerAsked` as JSON.
    pub ask: String,
    /// The first message of the proof. `None` for what needs none.
    pub proof: Option<(Knows, Vec<u8>)>,
}

/// After `Prove`, the asker sends its last message of the proof as bytes, and gets the
/// other one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProofStep {
    Prove(Vec<u8>),
    /// `PeerAnswer` as JSON.
    Answer(String),
}

/// What the Human typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Knows {
    /// The PIN of now.
    Pin,
    /// The one from when they said yes for that machine, if it is another one by now.
    PinBefore,
    Password,
}

/// What the Human allows a machine to do for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Ssh,
    Starts,
    /// Its settings, see `ControlAsk`.
    Control,
}

/// How a machine checks a PIN without learning it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinMark {
    /// As in `PeerMessage::Pin`: which PIN of the room this is.
    pub changed: u64,
    pub hash: Vec<u8>,
    pub verifier: Vec<u8>,
}

impl fmt::Debug for PinMark {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PinMark({}, ..)", self.changed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerAsked {
    /// Never `StartAsk::Allow`.
    Start(StartAsk),
    /// A Claude that takes over from the lead that was chosen in `replaces`.
    Lead {
        folder: Option<String>,
        replaces: Option<EntryId>,
    },
    /// An agent that ended and that murmur can start again.
    Wake {
        agent: Label,
    },
    Ssh(PeerSsh),
    Control(PeerControl),
    /// Runs Claude there to write a text, see `HelpAsk`.
    Help(PeerHelp),
    Allow {
        area: Area,
        /// The PIN of the room. `None` ends the yes.
        pin: Option<PinMark>,
        /// Where the SSH server listens. `None` keeps what is known.
        port: Option<u16>,
        /// Where agents may start. `None` keeps those that there are.
        folders: Option<StartFolders>,
    },
    /// About the machines of the Human, see `own`.
    Own(PeerOwn),
    /// By another person, for what this Human gave them, see `share`.
    Guest(GuestAsk),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PeerAnswer {
    Done,
    Start(StartReply),
    Ssh(PeerSshReply),
    Control(ControlReply),
    Help(HelpText),
    Own(PeerOwnAnswer),
    Guest(GuestAnswer),
    Unproven(ProofProblem),
    Failed(crate::Failure),
}

/// Why a machine does not believe that the Human is behind a request. Most name it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofProblem {
    Missing,
    /// The first yes from another machine.
    Password(String),
    /// It knows no password that it could compare.
    OnlyThere(String, Area),
    /// The PIN changed since the yes, and nobody showed there that it was the Human.
    Paused(String),
    WrongPin,
    WrongPassword(String),
    /// Too many wrong ones, for so many seconds.
    Wait(u64),
    /// It has not heard of the PIN of now yet.
    Behind(String),
}

impl fmt::Display for ProofProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => f.write_str("that machine needs proof that you decide this"),
            Self::Password(machine) => {
                write!(f, "the first yes for {machine} needs your murmur password")
            }
            Self::OnlyThere(machine, _) => {
                write!(
                    f,
                    "the first yes for {machine} is possible only on {machine}"
                )
            }
            Self::Paused(machine) => {
                write!(f, "the PIN changed since you said yes for {machine}")
            }
            Self::WrongPin => f.write_str("that machine did not accept the PIN"),
            Self::WrongPassword(machine) => write!(f, "{machine} did not accept the password"),
            Self::Wait(seconds) => {
                write!(f, "that machine takes no PIN or password for {seconds} s")
            }
            Self::Behind(machine) => write!(f, "{machine} does not know the PIN of now yet"),
        }
    }
}

impl std::error::Error for ProofProblem {}

impl Diagnostic for ProofProblem {
    fn code(&self) -> &'static str {
        match self {
            Self::Missing => "proof.missing",
            Self::Password(_) => "proof.password",
            Self::OnlyThere(..) => "proof.only_there",
            Self::Paused(_) => "proof.paused",
            Self::WrongPin => "proof.wrong_pin",
            Self::WrongPassword(_) => "proof.wrong_password",
            Self::Wait(_) => "proof.wait",
            Self::Behind(_) => "proof.behind",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Missing => "a machine never believes another one that you typed the PIN",
            Self::Password(_) => {
                "a machine that somebody took can change the PIN, but does not know the password"
            }
            Self::OnlyThere(..) => "nobody typed the password on it yet, so it cannot check one",
            Self::Paused(_) => "a machine that somebody took could have changed the PIN",
            Self::WrongPin => "each machine checks the PIN itself",
            Self::WrongPassword(_) => {
                "it is wrong, or it changed and that machine knows only the one of before"
            }
            Self::Wait(_) => "there were too many wrong ones",
            Self::Behind(_) => "the PIN changed a moment ago, or the machine was away",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::OnlyThere(machine, area) => {
                let command = match area {
                    Area::Ssh => format!("murmur ssh {machine} --allow"),
                    Area::Starts => "murmur agents allow-start on".into(),
                    Area::Control => "murmur machines allow-control on".into(),
                };
                return format!("run `{command}` on {machine} itself, and type the PIN");
            }
            Self::Missing => "update murmur on both machines, then try again",
            Self::Password(_) => "give the password too, or say yes on that machine itself",
            Self::Paused(_) => {
                "say yes again: with the old PIN or the password, or on that machine itself"
            }
            Self::WrongPin => "try again with the PIN of this room",
            Self::WrongPassword(_) => "try the password of before",
            Self::Wait(_) => "wait, then try again",
            Self::Behind(_) => "wait a moment, then try again",
        }
        .into()
    }
}
