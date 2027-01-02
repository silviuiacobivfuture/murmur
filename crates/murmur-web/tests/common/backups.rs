//! Backups and a lost machine, as the real daemon answers about them.

use std::path::PathBuf;

use murmur_core::Label;
use murmur_proto::{
    AutoBackup, BackupAgent, BackupAsk, BackupFile, BackupHas, BackupMade, BackupReply, BackupRoom,
    BackupState, Failure, LostPreview, Reply, RestorePreview, Restored, RoomFate, StillThere,
};

/// In Unix milliseconds.
pub const AT: u64 = 1_800_000_000_000;
/// Of each backup here.
pub const SECRET: &str = "a horse of its own";
/// A backup of a computer that is gone. Another machine still answers.
pub const OLD: &str = if cfg!(windows) {
    r"D:\disk\desk.murmur-backup"
} else {
    "/media/disk/desk.murmur-backup"
};
/// The same, and nobody answers.
pub const ALONE: &str = if cfg!(windows) {
    r"D:\disk\alone.murmur-backup"
} else {
    "/media/disk/alone.murmur-backup"
};

fn label(text: &str) -> Label {
    text.parse().unwrap()
}

fn failure(code: &str, message: &str) -> Reply {
    Reply::Failed(Failure {
        code: code.into(),
        message: message.into(),
        why: "it does not match".into(),
        fix: "type it again".into(),
    })
}

pub fn has() -> BackupHas {
    let room = |id, name, is_own| BackupRoom {
        id: [id; 16],
        name: label(name),
        is_own,
        entries: 40,
        newest: AT,
        agents: vec![BackupAgent {
            name: label("api"),
            folder: "/home/ann/api".into(),
        }],
    };
    BackupHas {
        at: AT,
        machine: label("desk"),
        version: "0.9.0".into(),
        system: "Linux".into(),
        rooms: vec![room(1, "home", true), room(2, "shop", false)],
        machines: vec![label("desk"), label("laptop")],
        plane: 1,
        files: None,
    }
}

pub fn state() -> BackupState {
    BackupState {
        auto: AutoBackup::default(),
        folder: "/home/ann/backups".into(),
        files: vec![BackupFile {
            file: OLD.into(),
            bytes: 2_000_000,
            at: AT,
            of: Some(label("laptop")),
        }],
        ..BackupState::default()
    }
}

fn preview(file: &std::path::Path) -> RestorePreview {
    let there = StillThere {
        machines: vec![label("laptop")],
        address: "100.64.0.7:47800".parse().unwrap(),
    };
    RestorePreview {
        has: has(),
        bytes: 2_000_000,
        rooms: vec![RoomFate::Back, RoomFate::Invite],
        replaces: vec!["Text for all agents".into()],
        no_folder: vec![BackupAgent {
            name: label("api"),
            folder: "/home/ann/api".into(),
        }],
        there: (file == std::path::Path::new(OLD)).then_some(there),
        has_password: true,
    }
}

pub fn answer(ask: &BackupAsk, password: &str) -> Reply {
    let secret = match ask {
        BackupAsk::Look { secret, .. } | BackupAsk::Restore { secret, .. } => Some(secret),
        _ => None,
    };
    if secret.is_some_and(|secret| secret.0 != SECRET) {
        return failure("backup.password", "this is not the password of the backup");
    }
    let typed = match ask {
        BackupAsk::Make { password, .. }
        | BackupAsk::Auto { password, .. }
        | BackupAsk::Lost { password, .. } => Some(password),
        BackupAsk::Restore { password, .. } => password.as_ref(),
        _ => None,
    };
    if typed.is_some_and(|typed| typed.0 != password) {
        return failure("pair.rejected", "that is not the password");
    }
    Reply::Backup(match ask {
        BackupAsk::Show => BackupReply::State(state()),
        BackupAsk::Make { file, .. } => BackupReply::Made(BackupMade {
            file: file.clone().unwrap_or_else(|| PathBuf::from(OLD)),
            bytes: 2_000_000,
            has: has(),
        }),
        BackupAsk::Auto { settings, .. } => BackupReply::State(BackupState {
            auto: settings.clone(),
            has_secret: true,
            ..state()
        }),
        BackupAsk::Look { file, .. } => BackupReply::Preview(preview(file)),
        BackupAsk::Restore { .. } => BackupReply::Restored(Restored {
            rooms: vec![label("home")],
            waiting: Vec::new(),
            invite: vec![label("shop")],
            no_folder: Vec::new(),
            before: Some("/home/ann/before.murmur-backup".into()),
            still: None,
        }),
        BackupAsk::LookLost { machine } => BackupReply::Lost(LostPreview {
            machine: machine.clone(),
            online: true,
            rooms: vec![label("home"), label("shop")],
            only_there: vec![label("garden")],
            leads: vec!["lead in home".into()],
            serves_page: false,
            plane: true,
            backups: state().files,
        }),
        BackupAsk::Lost { .. } => BackupReply::Removed {
            missed: vec![label("client")],
        },
    })
}
