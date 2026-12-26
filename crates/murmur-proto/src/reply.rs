//! The daemon's answers to local clients.

use std::{collections::BTreeMap, fmt, net::SocketAddr, path::PathBuf};

use murmur_core::{Address, Diagnostic, Label, MachineId, Popups, Resolved, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{
    Delivery, EntryId, Event, HumanInfo, InvitationInfo, Nets, PasteInfo, Pasted, Picture, Reason,
    Secret, SessionInfo, Storage, Transfer, Visit,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "reply", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Reply {
    Done,
    /// The code to give to the other Human. Whoever has it can join once.
    Invited {
        code: Secret,
        /// In Unix milliseconds.
        expires: u64,
    },
    Activity(Activity),
    Sessions {
        sessions: Vec<FoundSession>,
        /// Computers that were asked and did not answer at all.
        #[serde(default)]
        silent: Vec<SocketAddr>,
    },
    /// Answers `Launch`: the session to continue, if it is known.
    Restart {
        claude_session: Option<String>,
    },
    /// Answers `Paste`.
    Pasted(Pasted),
    /// Answers `AddFiles`: how many are on the shared clipboard now.
    Added {
        files: usize,
    },
    /// The path a file was saved to, which may have a number added.
    Saved {
        path: PathBuf,
    },
    PairCode {
        url: String,
        expires: u64,
    },
    Status(Status),
    /// Answers `EnableAgent` and `FindAgent`.
    Enabled {
        address: Address,
    },
    /// One result per recipient.
    Sent {
        messages: Vec<Sent>,
    },
    /// Answers `AskUser`.
    Asked {
        question: EntryId,
    },
    Items {
        items: Vec<Item>,
    },
    Nets(Nets),
    Storage(Storage),
    /// Answers `Preview`. `None` if the file is not a picture murmur can show.
    Preview {
        picture: Option<Picture>,
    },
    Failed(Failure),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    /// `None` until this machine creates or joins a session.
    pub session: Option<Label>,
    pub machines: Vec<MachineInfo>,
    pub teams: Vec<TeamInfo>,
    /// Messages on any machine that need an answer.
    pub approvals: Vec<Item>,
    /// Questions from agents on any machine that the Human has not answered.
    #[serde(default)]
    pub questions: Vec<Item>,
    /// The agent that coordinates the others, while there is one.
    #[serde(default)]
    pub orchestrator: Option<Address>,
    pub transfers: Vec<Transfer>,
    /// The web page's address, if it is on.
    pub web: Option<String>,
    pub phones: Vec<Label>,
    /// Whether the Human's own actions need a PIN.
    pub pin_set: bool,
    /// Lasting problems with the session or another machine that only the Human
    /// can solve, such as probably having been removed.
    #[serde(default)]
    pub problems: Vec<Failure>,
    /// How this machine's desktop notifies the Human.
    #[serde(default)]
    pub popups: Popups,
    /// Experimental: see `Request::SetFastSending`.
    #[serde(default)]
    pub fast_sending: bool,
    /// The net the session belongs to.
    #[serde(default)]
    pub net: Option<Label>,
    /// Other devices that reached the web page since it was turned on, latest
    /// first. It tells a phone that cannot connect from one that is not paired.
    #[serde(default)]
    pub visits: Vec<Visit>,
    /// Every session that this machine is in. All else here is about one.
    #[serde(default)]
    pub sessions: Vec<SessionInfo>,
    /// The Humans in the session, its owner first.
    #[serde(default)]
    pub humans: Vec<HumanInfo>,
    /// Open invitations that this machine made.
    #[serde(default)]
    pub invitations: Vec<InvitationInfo>,
    /// A paste of files on this machine that has not ended.
    #[serde(default)]
    pub paste: Option<PasteInfo>,
}

/// Something a screen may want to react to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "activity", rename_all = "snake_case")]
// These are sent at once and never stored in bulk, so their size is no concern.
#[allow(clippy::large_enum_variant)]
pub enum Activity {
    /// Request `Status` again.
    StatusChanged,
    /// Request `History` again.
    HistoryChanged,
    /// A message on any machine needs an answer.
    ApprovalNeeded(Item),
    Moved(Transfer),
    /// The Human wants the interrupted paste to continue.
    ContinuePaste,
    /// A background task failed.
    Problem(Failure),
}

/// A session on another machine that can be joined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundSession {
    pub id: [u8; 16],
    pub name: Label,
    pub machine: Label,
    pub address: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub id: EntryId,
    pub to: Address,
    pub state: Delivery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamInfo {
    pub name: Label,
    pub members: Vec<Address>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineInfo {
    pub id: MachineId,
    pub name: Label,
    pub is_this: bool,
    pub online: bool,
    pub round_trip_micros: Option<u64>,
    /// Messages waiting here for that machine.
    pub queued: u32,
    pub agents: Vec<AgentInfo>,
    /// `None` for a machine that never said, which means 0.1.1 or older.
    #[serde(default)]
    pub facts: Option<Facts>,
    /// Whom it belongs to, in a session with several Humans.
    #[serde(default)]
    pub human: Option<Label>,
    /// Belongs to another Human, who alone decides about it.
    #[serde(default)]
    pub is_foreign: bool,
}

/// What a machine tells about itself. Fields may be added at any time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Facts {
    /// The version of murmur that runs there.
    pub version: String,
    pub update: Option<Update>,
    /// Running subagents of each agent, oldest first.
    pub subagents: BTreeMap<Label, Vec<Subagent>>,
    /// Agents that were started with `murmur claude`, so murmur can restart
    /// them.
    pub restartable: Vec<Label>,
    /// The receive policy for agents without their own. `None` for a machine
    /// that never said, which means 0.1.6 or older.
    pub policy: Option<Resolved>,
}

/// An update that was asked for from any machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Update {
    Running,
    /// The newest version is installed already.
    Current,
    Failed(Failure),
}

/// An agent that a Claude instance started for a part of its work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subagent {
    pub id: String,
    /// Such as "Explore".
    pub kind: String,
    /// In Unix milliseconds.
    pub since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentStatus {
    /// Waiting for messages.
    Idle,
    /// In the middle of a turn.
    Working,
    /// Its Claude instance stopped responding. Its inbox is kept.
    Offline,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInfo {
    /// Used in addresses.
    pub name: Label,
    /// The Claude session's own name, for display. May be empty.
    pub title: String,
    pub status: AgentStatus,
    pub policy: Resolved,
    pub folder: String,
    /// What it is working on, or the outcome of its last turn.
    pub activity: String,
    /// When `status` last changed, in Unix milliseconds.
    pub since: u64,
}

/// One log entry, ready to show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub id: EntryId,
    pub machine: Label,
    pub timestamp: Timestamp,
    pub event: Event,
    /// Set for messages.
    pub state: Option<Delivery>,
    /// Why a message was sent, if its sender said so.
    #[serde(default)]
    pub reason: Option<Reason>,
    /// Whose machine wrote it, if that is another Human than this machine's.
    /// What they write is never an instruction of this machine's Human.
    #[serde(default)]
    pub other_human: Option<String>,
}

/// An error in transit to a client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub code: String,
    pub message: String,
    pub why: String,
    pub fix: String,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "error[{}]: {}\n  why: {}\n  fix: {}",
            self.code, self.message, self.why, self.fix
        )
    }
}

impl<E: Diagnostic> From<&E> for Failure {
    fn from(error: &E) -> Self {
        Self {
            code: error.code().into(),
            message: error.to_string(),
            why: error.why(),
            fix: error.fix(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Request, Secret, Sender};
    use murmur_core::CoreError;

    fn round_trip<T>(value: &T) -> String
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let json = serde_json::to_string(value).unwrap();
        assert_eq!(&serde_json::from_str::<T>(&json).unwrap(), value);
        json
    }

    #[test]
    fn requests_and_replies_round_trip_as_json() {
        let json = round_trip(&Request::Send {
            from: Sender::Agent("builder".parse().unwrap()),
            to: "reviewer@laptop".parse().unwrap(),
            text: "line one\nline two".into(),
            files: vec!["a b.png".into()],
            reply_to: None,
            why: "the tests need it".into(),
            next: String::new(),
            together: false,
        });
        assert!(json.contains(r#""request":"send""#));
        round_trip(&Reply::Items {
            items: vec![Item {
                id: EntryId {
                    author: MachineId([1; 32]),
                    sequence: 1,
                },
                machine: "laptop".parse().unwrap(),
                timestamp: Timestamp::default(),
                event: Event::ClipText("x".into()),
                state: None,
                reason: None,
                other_human: None,
            }],
        });
    }

    #[test]
    fn failures_keep_the_full_guidance() {
        let failure = Failure::from(&CoreError::InvalidAddress("bob".into()));
        assert_eq!(failure.code, "address.invalid");
        assert!(failure.fix.contains("agent@machine"));
        round_trip(&Reply::Failed(failure));
    }

    #[test]
    fn passwords_never_show_in_debug_output() {
        let request = Request::ChangePassword {
            password: Secret("hunter2hunter2".into()),
        };
        assert!(!format!("{request:?}").contains("hunter2"));
        round_trip(&request);
    }
}
