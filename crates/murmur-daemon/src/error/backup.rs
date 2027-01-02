//! What can go wrong with a backup, with a restore, and with a machine that is lost.

use std::{fmt, path::PathBuf};

use murmur_core::{Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackupError {
    /// A backup or a restore runs already.
    Running,
    WrongPassword,
    /// It was cut or changed.
    Damaged(PathBuf),
    NotABackup(PathBuf),
    /// A newer version of murmur made it.
    Newer(String),
    Exists(PathBuf),
    /// The path is not absolute, or its folder is not there.
    Folder(PathBuf),
    Write(PathBuf, String),
    DiskFull(PathBuf),
    Read(PathBuf, String),
    /// The automatic ones have no password yet.
    NoPassword,
    /// The automatic ones do not work for this many days.
    Late(u64),
    /// These machines of the backup answer, and nobody said that they are lost.
    StillThere(Vec<Label>),
    /// It was stopped before it was ready, so nothing changed.
    Staging(String),
    NothingThere,
    ThisMachine,
    UnknownMachine(Label),
    /// The room went on from a backup, and a machine of before still has its own copy.
    Apart {
        room: Label,
        machine: Label,
    },
    /// Another machine has no place for a copy.
    NoPlace,
}

impl fmt::Display for BackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Running => f.write_str("a backup or a restore is running already"),
            Self::WrongPassword => f.write_str("this is not the password of the backup"),
            Self::Damaged(file) => write!(f, "the backup {} is damaged", file.display()),
            Self::NotABackup(file) => write!(f, "{} is not a backup of murmur", file.display()),
            Self::Newer(version) => write!(f, "murmur {version} made this backup"),
            Self::Exists(file) => write!(f, "{} is there already", file.display()),
            Self::Folder(folder) => {
                write!(f, "no backup can be written to {}", folder.display())
            }
            Self::Write(file, _) | Self::DiskFull(file) => {
                write!(f, "the backup {} was not made", file.display())
            }
            Self::Read(file, _) => write!(f, "the backup {} cannot be read", file.display()),
            Self::NoPassword => f.write_str("automatic backups have no password yet"),
            Self::Late(days) => write!(f, "there is no new backup for {days} days"),
            Self::StillThere(names) => {
                let names: Vec<_> = names.iter().map(Label::as_str).collect();
                write!(
                    f,
                    "machines of this backup are still there: {}",
                    names.join(", ")
                )
            }
            Self::Staging(_) => f.write_str("the restore stopped, and nothing changed"),
            Self::NothingThere => f.write_str("there is nothing to back up"),
            Self::ThisMachine => f.write_str("this machine cannot say that it is lost itself"),
            Self::UnknownMachine(name) => write!(f, "none of your machines is called {name}"),
            Self::Apart { room, machine } => {
                write!(f, "{machine} has another copy of the room {room}")
            }
            Self::NoPlace => f.write_str("there is no place for a copy of the backup"),
        }
    }
}

impl std::error::Error for BackupError {}

impl Diagnostic for BackupError {
    fn code(&self) -> &'static str {
        match self {
            Self::Running => "backup.running",
            Self::WrongPassword => "backup.password",
            Self::Damaged(_) => "backup.damaged",
            Self::NotABackup(_) => "backup.not_one",
            Self::Newer(_) => "backup.newer",
            Self::Exists(_) => "backup.exists",
            Self::Folder(_) => "backup.folder",
            Self::Write(..) => "backup.write",
            Self::DiskFull(_) => "backup.disk_full",
            Self::Read(..) => "backup.read",
            Self::NoPassword => "backup.no_password",
            Self::Late(_) => "backup.late",
            Self::StillThere(_) => "backup.still_there",
            Self::Staging(_) => "backup.not_restored",
            Self::NothingThere => "backup.nothing",
            Self::ThisMachine => "backup.this_machine",
            Self::UnknownMachine(_) => "backup.unknown_machine",
            Self::Apart { .. } => "backup.apart",
            Self::NoPlace => "backup.no_place",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Running => "only one of them can run at a time",
            Self::WrongPassword => {
                "a backup has its own password, and it can be another one than that of murmur"
            }
            Self::Damaged(_) => "it was cut or changed after murmur wrote it, so none of it counts",
            Self::NotABackup(_) => "it does not begin as a backup does",
            Self::Newer(_) => "murmur on this machine is older and does not know all that is in it",
            Self::Exists(_) => "murmur never writes over a file",
            Self::Folder(_) => "it is not a full path, or the folder is not there",
            Self::Write(_, detail) | Self::Read(_, detail) | Self::Staging(detail) => {
                return detail.clone();
            }
            Self::DiskFull(_) => "the disk is full",
            Self::NoPassword => "murmur encrypts each backup, so it needs one",
            Self::Late(_) => "each automatic backup since then failed, or this machine was off",
            Self::StillThere(_) => {
                "they have the rooms. Two copies of a room that do not know each other would go \
                 different ways"
            }
            Self::NothingThere => "this machine is in no room",
            Self::ThisMachine => "the machine that you take away cannot be the one that you use",
            Self::UnknownMachine(_) => "it was removed already, or it has another name",
            Self::Apart { .. } => {
                "the room here came back from a backup. The copy there is from before, and nothing \
                 passes between the two"
            }
            Self::NoPlace => "the disk of that machine is almost full",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Running => "wait until it is ready, then try again",
            Self::WrongPassword => "enter the password that you chose for the backups",
            Self::Damaged(_) => {
                "use another backup. `murmur backup list` shows those that are here"
            }
            Self::NotABackup(_) => "choose a file that ends with .murmur-backup",
            Self::Newer(_) => "run `murmur update`, then try again",
            Self::Exists(_) => "choose another name, or delete that file first",
            Self::Folder(_) => "choose a folder that is there, with its full path",
            Self::Write(..) => "check that you can write to the folder, then run `murmur backup`",
            Self::DiskFull(_) => "free some space or choose another disk, then run `murmur backup`",
            Self::Read(..) => "check the path, and that the disk is connected",
            Self::NoPassword => "run `murmur backup auto on` and choose a password",
            Self::Late(_) => "run `murmur backup` now, and read what it says",
            Self::StillThere(names) => {
                let lost: String = names.iter().map(|name| format!(" --lost {name}")).collect();
                return format!(
                    "add `--through` with the address of one of them to log in there. Only if \
                     all of them are lost, add{lost}"
                );
            }
            Self::Staging(_) => "correct that, then run `murmur restore` again",
            Self::NothingThere => "run `murmur setup` first",
            Self::ThisMachine => "do this on another machine of yours",
            Self::UnknownMachine(_) => "run `murmur machines` to see their names",
            Self::Apart { room, machine } => {
                return format!(
                    "on {machine}, run `murmur --room {room} leave`, then `murmur join {room}`"
                );
            }
            Self::NoPlace => "free some space on that machine",
        }
        .into()
    }
}
