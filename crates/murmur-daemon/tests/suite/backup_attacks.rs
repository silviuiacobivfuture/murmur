//! Who must not make, read or bring back a backup, and files that somebody changed.

use std::{fs, path::Path};

use murmur_client::place::Place;
use murmur_proto::{AutoBackup, BackupAsk, Request};

use crate::common::{backups::*, *};

/// Everything that can be asked about backups, with the right passwords.
fn everything(file: &Path) -> Vec<BackupAsk> {
    vec![
        BackupAsk::Show,
        BackupAsk::Make {
            file: None,
            secret: secret(SECRET),
            files: true,
            password: secret(PASSWORD),
        },
        BackupAsk::Auto {
            settings: AutoBackup {
                on: true,
                ..AutoBackup::default()
            },
            secret: Some(secret(SECRET)),
            password: secret(PASSWORD),
        },
        BackupAsk::Look {
            file: file.into(),
            secret: secret(SECRET),
        },
        BackupAsk::Restore {
            file: file.into(),
            secret: secret(SECRET),
            machine: label("desk"),
            how: alone(&[]),
            password: Some(secret(PASSWORD)),
        },
        BackupAsk::LookLost {
            machine: label("beta"),
        },
        BackupAsk::Lost {
            machine: label("beta"),
            password: secret(PASSWORD),
        },
    ]
}

/// Also if it read the passwords somewhere.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_do_nothing_with_backups() {
    let all = household(2).await;
    let made = all[0].save("mine", false).await;
    let empty = Machine::start(&Addresses::default()).await;
    for machine in [&all[0], &empty] {
        *machine.place.lock().unwrap() = Place::Agent;
        for ask in everything(&made.file) {
            let code = machine.ask_once(&[&Request::Backup(ask.clone())]).await;
            let code = code.unwrap_err().failure().code;
            assert_eq!(code, "login.agent", "{ask:?}");
        }
        *machine.place.lock().unwrap() = Place::Terminal("tests".into());
    }
    assert_eq!(all[0].status().await.machines.len(), 2);
    assert!(empty.status().await.room.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_murmur_password_makes_restores_and_removes_nothing() {
    let all = household(2).await;
    let made = all[0].save("mine", false).await;
    for mut ask in everything(&made.file) {
        match &mut ask {
            BackupAsk::Make { password, .. }
            | BackupAsk::Auto { password, .. }
            | BackupAsk::Lost { password, .. } => *password = secret("a wrong password"),
            BackupAsk::Restore { password, .. } => *password = Some(secret("a wrong password")),
            _ => continue,
        }
        let code = all[0].backup(ask.clone()).await.unwrap_err();
        assert!(
            matches!(code.as_str(), "pair.rejected" | "pair.wait"),
            "{code}: {ask:?}"
        );
    }
    assert_eq!(all[0].status().await.machines.len(), 2);
    assert!(!all[0].backups().await.auto.on);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_short_password_is_no_password_for_a_backup() {
    let all = household(1).await;
    let ask = BackupAsk::Make {
        file: Some(all[0].file("short")),
        secret: secret("short"),
        files: false,
        password: secret(PASSWORD),
    };
    assert!(all[0].backup(ask).await.is_err());
    assert!(!all[0].file("short").exists());
}

/// Cut or changed at places all over the file. `murmur-store` tries each byte.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_that_was_cut_or_changed_changes_nothing() {
    let all = household(1).await;
    let made = all[0].save("whole", false).await;
    let whole = fs::read(&made.file).unwrap();
    let new = Machine::start(&Addresses::default()).await;
    let bad = new.file("bad");
    let mut places: Vec<_> = (0..12).map(|part| part * (whole.len() - 1) / 11).collect();
    places.extend([14, 15, 31, 47, whole.len() - 2]);
    for place in places {
        let mut changed = whole.clone();
        changed[place] ^= 1;
        for (what, bytes) in [("changed", &changed[..]), ("cut", &whole[..place])] {
            fs::write(&bad, bytes).unwrap();
            let code = new.look_into(&bad, SECRET).await.unwrap_err();
            let is_known = ["backup.damaged", "backup.not_one", "backup.newer"];
            assert!(is_known.contains(&&*code), "{what} at {place}: {code}");
            let code = new.bring_back(&bad, "desk", alone(&[])).await.unwrap_err();
            assert!(is_known.contains(&&*code), "{what} at {place}: {code}");
        }
    }
    assert!(new.status().await.room.is_none());
    assert!(!new.folder.path().join("data/restoring").exists());
    new.look_into(&made.file, SECRET).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_password_of_the_backup_says_so() {
    let all = household(1).await;
    let made = all[0].save("mine", false).await;
    for wrong in [PASSWORD, "", "a horse of its own "] {
        let code = all[0].look_into(&made.file, wrong).await.unwrap_err();
        assert_eq!(code, "backup.password", "{wrong:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_backup_comes_back_and_a_newer_one_waits_for_an_update() {
    for (version, ends) in [("0.8.0", None), ("99.0.0", Some("backup.newer"))] {
        let mut a = household(1).await.remove(0);
        a.stop().await;
        a.version = version.into();
        a.resume().await;
        let before = kept(&a).await;
        let made = a.save("other", false).await;
        a.stop().await;
        let new = Machine::start(&Addresses::default()).await;
        let done = new.bring_back(&made.file, "desk", alone(&[])).await;
        match ends {
            Some(code) => assert_eq!(done.unwrap_err(), code),
            None => {
                done.unwrap();
                new.until_back(&before).await;
                assert_eq!(kept(&new).await, before);
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_that_is_there_is_never_replaced() {
    let all = household(1).await;
    let file = all[0].file("mine");
    fs::write(&file, "something else").unwrap();
    let ask = BackupAsk::Make {
        file: Some(file.clone()),
        secret: secret(SECRET),
        files: false,
        password: secret(PASSWORD),
    };
    assert_eq!(all[0].backup(ask).await.unwrap_err(), "backup.exists");
    assert_eq!(fs::read_to_string(&file).unwrap(), "something else");
}

/// No name of a room, text or password can be read in the file.
#[tokio::test(flavor = "multi_thread")]
async fn a_backup_says_nothing_without_its_password() {
    let all = household(1).await;
    let made = all[0].save("mine", false).await;
    let bytes = fs::read(&made.file).unwrap();
    for text in ["home", "alpha", "Sell books", PASSWORD, SECRET, "verifier"] {
        let found = bytes
            .windows(text.len())
            .any(|part| part == text.as_bytes());
        assert!(!found, "{text}");
    }
}
