//! Backups of a machine, bringing one back, and a machine that is lost. Only for the Human.

use std::{net::SocketAddr, path::PathBuf};

use murmur_core::Label;
use serde::{Deserialize, Serialize};

use crate::{Failure, Needs, Rule, Secret, rules::rule};

/// What the files are called at the end.
pub const BACKUP_ENDING: &str = "murmur-backup";
/// Without a backup for this long, murmur warns. Only if it makes them by itself.
pub const BACKUP_LATE_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Of one file, in an answer to `PeerOwn::Backup`.
/// As Base64 it is still less than a frame between machines can have.
pub const BACKUP_PART: usize = 384 * 1024;

/// What no backup has. Each screen says it.
pub const NOT_IN_BACKUP: [&str; 6] = [
    "The key of this machine. A computer with the backup gets a new one, so nobody can pretend \
     to be this machine.",
    "Phones and browsers that signed in, and what other machines may do here. You allow that again.",
    "Hotkeys, notifications, and the look of the window. Set them again.",
    "Automatic backups. Turn them on again.",
    "The log of murmur itself, which `murmur logs` shows.",
    "Your Claude Code conversations. They are files of Claude Code.",
];

/// What somebody who has a lost machine can still read there.
pub const THIEF_READS: [&str; 4] = [
    "All messages, clips and files that were on it until now, if the disk is not encrypted.",
    "The keys of your Plane accounts that murmur had there. Make new ones in Plane.",
    "What checks your murmur password and your PIN. Choose new ones, since a short one can be \
     guessed.",
    "Copies of backups on it. Nobody can open them without the password of the backup.",
];

/// What murmur does by itself. Off until the Human turns it on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoBackup {
    pub on: bool,
    /// `None` is the folder `backups` beside the data of murmur.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folder: Option<PathBuf>,
    /// Also on the other machines of the Human.
    pub copies: bool,
    /// With the files that were sent and received.
    pub files: bool,
}

/// How a machine with a backup comes back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RestoreHow {
    /// No other machine of the Human is left, so the rooms go on from the backup.
    Alone {
        /// Those of the backup that answer now and are lost all the same. Each has to be
        /// named, or nothing happens.
        #[serde(default)]
        lost: Vec<Label>,
    },
    /// Another machine is there. This one logs in through it, and gets the rooms from it.
    Through {
        through: SocketAddr,
        /// The murmur password of now.
        password: Secret,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case")]
pub enum BackupAsk {
    /// Answered by `BackupReply::State`.
    Show,
    /// Makes one now.
    Make {
        /// A file or a folder. `None` is the folder of the automatic ones.
        #[serde(default)]
        file: Option<PathBuf>,
        /// The password that the backup gets.
        secret: Secret,
        #[serde(default)]
        files: bool,
        /// That of murmur.
        password: Secret,
    },
    Auto {
        settings: AutoBackup,
        /// The password of the backups. It can stay out if there is one already.
        #[serde(default)]
        secret: Option<Secret>,
        password: Secret,
    },
    /// Reads the whole file and says what a restore would do. Nothing changes.
    Look { file: PathBuf, secret: Secret },
    Restore {
        file: PathBuf,
        secret: Secret,
        /// The name that this machine gets.
        machine: Label,
        how: RestoreHow,
        /// The murmur password of this machine, if it has one.
        #[serde(default)]
        password: Option<Secret>,
    },
    /// What it means that a machine is lost. Nothing changes.
    LookLost { machine: Label },
    /// Takes it out of everything.
    Lost { machine: Label, password: Secret },
}

impl BackupAsk {
    pub(crate) fn rule(&self) -> Rule {
        match self {
            // Their handler refuses an agent.
            Self::Show | Self::LookLost { .. } => rule(Needs::Nothing),
            // Their handler compares what is in them, as for `LoginAsk::Remove`.
            _ => Rule {
                manages: true,
                ..rule(Needs::Proof)
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "backup", rename_all = "snake_case")]
pub enum BackupReply {
    State(BackupState),
    Made(BackupMade),
    Preview(RestorePreview),
    Restored(Restored),
    Lost(LostPreview),
    /// The rooms in which the machine could not be removed.
    Removed {
        missed: Vec<Label>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupMade {
    pub file: PathBuf,
    pub bytes: u64,
    pub has: BackupHas,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupFile {
    pub file: PathBuf,
    pub bytes: u64,
    /// In Unix milliseconds.
    pub at: u64,
    /// The machine that it is of, if another one left it here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<Label>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BackupState {
    pub auto: AutoBackup,
    /// There is a password for the automatic ones.
    pub has_secret: bool,
    /// Where the automatic ones go.
    pub folder: PathBuf,
    /// The last automatic one that worked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last: Option<u64>,
    /// What is wrong since then.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub problem: Option<Failure>,
    /// Machines that have the newest one, and those that do not.
    pub copied: Vec<Label>,
    pub not_copied: Vec<Label>,
    /// The newest first, with those of other machines.
    pub files: Vec<BackupFile>,
}

/// What is in a backup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupHas {
    /// In Unix milliseconds.
    pub at: u64,
    pub machine: Label,
    /// Of murmur.
    pub version: String,
    pub system: String,
    pub rooms: Vec<BackupRoom>,
    /// The machines of the Human at that time, this one among them.
    pub machines: Vec<Label>,
    /// How many accounts of Plane.
    pub plane: u32,
    /// Sent and received files, if they are in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub files: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupRoom {
    pub id: [u8; 16],
    pub name: Label,
    /// The Human made it, and was not invited.
    pub is_own: bool,
    pub entries: u64,
    /// The time of the newest entry.
    pub newest: u64,
    pub agents: Vec<BackupAgent>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupAgent {
    pub name: Label,
    pub folder: String,
}

/// What a restore does with a room of the backup.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomFate {
    /// This machine is in it, and what it has is as new or newer.
    Stays,
    /// It goes on from the backup.
    Back,
    /// Another machine of the Human has it, so it comes from there.
    FromOthers,
    /// It is the room of somebody else, who has to invite this machine again.
    Invite,
}

impl RoomFate {
    pub fn words(self) -> &'static str {
        match self {
            Self::Stays => "is on this machine and stays as it is",
            Self::Back => "comes back from the backup",
            Self::FromOthers => "comes from your other machine",
            Self::Invite => "belongs to somebody else: ask for a new invitation",
        }
    }
}

/// A machine of the backup that answers now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StillThere {
    pub machines: Vec<Label>,
    pub address: SocketAddr,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestorePreview {
    pub has: BackupHas,
    pub bytes: u64,
    /// What happens to each room, in the order of `has.rooms`, if the machine comes back
    /// alone.
    pub rooms: Vec<RoomFate>,
    /// Settings of this machine that are replaced.
    pub replaces: Vec<String>,
    /// Agents whose folder is not on this computer.
    pub no_folder: Vec<BackupAgent>,
    /// Another machine of the Human that answers now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub there: Option<StillThere>,
    /// This machine has a password of its own, which the restore needs.
    pub has_password: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Restored {
    /// The rooms that came back.
    pub rooms: Vec<Label>,
    /// Those that wait for another machine, or could not be entered.
    pub waiting: Vec<Label>,
    /// Rooms of other people.
    pub invite: Vec<Label>,
    pub no_folder: Vec<BackupAgent>,
    /// The state from before, if there was something.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<PathBuf>,
    /// The machine of the backup, if it is still one of the Human's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still: Option<Label>,
}

/// What happens if a machine is lost.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LostPreview {
    pub machine: Label,
    /// It answers now.
    pub online: bool,
    pub rooms: Vec<Label>,
    /// Rooms of the Human that no other machine has. They end with it, except from a backup.
    pub only_there: Vec<Label>,
    /// Leads that run there, as `agent in room`.
    pub leads: Vec<String>,
    pub serves_page: bool,
    /// Plane was connected through no other machine.
    pub plane: bool,
    /// Backups of it on this machine.
    pub backups: Vec<BackupFile>,
}

/// One piece of a backup for another machine of the Human.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupPiece {
    /// The time of the backup, which is its name there.
    pub at: u64,
    pub bytes: u64,
    /// BLAKE3 of the whole file.
    pub hash: [u8; 32],
    pub from: u64,
    /// Base64. Empty to ask how much is there.
    pub piece: String,
}

impl std::fmt::Debug for BackupPiece {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BackupPiece({} of {})", self.from, self.bytes)
    }
}
