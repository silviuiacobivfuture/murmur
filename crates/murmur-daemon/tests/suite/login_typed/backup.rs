//! The requests about backups, which all have the password in them.

use super::*;

pub(super) fn rows() -> Vec<Row> {
    let backup = |ask: BackupAsk| Request::Backup(ask);
    let lost = |password: &str| {
        let (machine, password) = (label("nobody"), secret(password));
        backup(BackupAsk::Lost { machine, password })
    };
    let nowhere = || std::path::PathBuf::from("/no/such/folder/a.murmur-backup");
    let make = |password: &str| {
        backup(BackupAsk::Make {
            file: Some(nowhere()),
            secret: secret(NEW),
            files: false,
            password: secret(password),
        })
    };
    let auto = |password: &str| {
        backup(BackupAsk::Auto {
            settings: AutoBackup::default(),
            secret: None,
            password: secret(password),
        })
    };
    let restore = |password: &str| {
        backup(BackupAsk::Restore {
            file: nowhere(),
            secret: secret(NEW),
            machine: label("alpha"),
            how: RestoreHow::Alone { lost: Vec::new() },
            password: some(password),
        })
    };
    vec![
        // Who is there is no secret here. Nothing is compared for somebody who is not.
        (lost(WRONG), "backup.unknown_machine", false),
        (lost(PASSWORD), "backup.unknown_machine", false),
        (make(WRONG), "pair.rejected", false),
        (make(PASSWORD), "backup.folder", false),
        (auto(WRONG), "pair.rejected", false),
        (auto(PASSWORD), "done", true),
        (restore(WRONG), "pair.rejected", false),
        (restore(PASSWORD), "backup.read", false),
    ]
}
