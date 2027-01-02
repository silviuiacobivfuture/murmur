//! A machine that was lost is out of everything, and does not come back, also not with a
//! backup from before.

use murmur_proto::{BackupAsk, BackupReply, LostPreview, Request, Status};

use crate::common::{backups::*, *};

const NEW: &str = "completely new words";

async fn what_it_has(machine: &Machine, lost: &str) -> LostPreview {
    let ask = BackupAsk::LookLost {
        machine: label(lost),
    };
    match machine.backup(ask).await.unwrap() {
        BackupReply::Lost(found) => found,
        other => panic!("unexpected {other:?}"),
    }
}

async fn is_lost(machine: &Machine, lost: &str) {
    let ask = BackupAsk::Lost {
        machine: label(lost),
        password: secret(PASSWORD),
    };
    let done = machine.backup(ask).await.unwrap();
    assert!(matches!(done, BackupReply::Removed { .. }));
}

async fn changes_password(machine: &Machine) {
    let change = Request::ChangePassword {
        password: secret(NEW),
        current: Some(secret(PASSWORD)),
    };
    machine.ask(change).await.unwrap();
}

fn without(name: &'static str) -> impl Fn(&Status) -> bool {
    move |status| !names(status).contains(name)
}

#[tokio::test(flavor = "multi_thread")]
async fn it_says_first_what_only_that_machine_has() {
    let all = household(3).await;
    another_room(&all[1], "studio", "beta").await;
    let mut found = what_it_has(&all[0], "beta").await;
    for _ in 0..200 {
        if !found.only_there.is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        found = what_it_has(&all[0], "beta").await;
    }
    assert!(found.online);
    assert_eq!(found.only_there, [label("studio")]);
    assert_eq!(found.rooms.len(), 2);
    // To look changed nothing.
    assert_eq!(names(&all[0].status().await).len(), 3);
    for (name, code) in [
        ("alpha", "backup.this_machine"),
        ("nobody", "backup.unknown_machine"),
    ] {
        for ask in [
            BackupAsk::LookLost {
                machine: label(name),
            },
            BackupAsk::Lost {
                machine: label(name),
                password: secret(PASSWORD),
            },
        ] {
            assert_eq!(all[0].backup(ask).await.unwrap_err(), code, "{name}");
        }
    }
}

/// The thief has the machine, its backup, the password of the backup and the old password.
#[tokio::test(flavor = "multi_thread")]
async fn it_does_not_come_back_with_an_old_backup() {
    let mut all = household(3).await;
    let made = all[1].save("old", false).await;
    all[1].stop().await;
    is_lost(&all[0], "beta").await;
    changes_password(&all[0]).await;
    for machine in [&all[0], &all[2]] {
        machine.until_again("beta is out", without("beta")).await;
    }
    all[1].resume().await;
    // Its rooms are still on it, so the backup changes none of them.
    let back = all[1].bring_back(&made.file, "beta", alone(&["alpha", "gamma"]));
    let _ = back.await;
    // And on another computer.
    let other = Machine::start(&all[0].addresses).await;
    let address = found(&other).await;
    let code = other.bring_back(&made.file, "beta", through(address, PASSWORD));
    assert_eq!(code.await.unwrap_err(), "pair.rejected");
    let lost = ["alpha", "beta", "gamma"];
    other
        .bring_back(&made.file, "beta", alone(&lost))
        .await
        .unwrap();
    let text = |status: &Status| status.settings.purpose.text == "Sell books";
    other.until_again("a copy of its own", text).await;
    wants(&all[0], "Only for us").await;
    all[2]
        .until("the others go on", |status| {
            status.settings.purpose.text == "Only for us"
        })
        .await;
    tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    for machine in [&all[0], &all[2]] {
        assert_eq!(names(&machine.status().await).len(), 2);
    }
    for machine in [&all[1], &other] {
        assert_eq!(machine.status().await.settings.purpose.text, "Sell books");
    }
}

/// A room that only the lost machine had comes back from its backup.
#[tokio::test(flavor = "multi_thread")]
async fn what_only_it_had_comes_back_on_a_machine_that_is_left() {
    let mut all = household(2).await;
    another_room(&all[1], "studio", "beta").await;
    let made = all[1].save("both", false).await;
    assert_eq!(made.has.rooms.len(), 2);
    all[1].stop().await;
    is_lost(&all[0], "beta").await;
    all[0]
        .bring_back(&made.file, "alpha", alone(&["alpha"]))
        .await
        .unwrap();
    let has_both = |status: &Status| status.rooms.len() == 2;
    let status = all[0].until_again("both rooms", has_both).await;
    assert!(status.rooms.iter().any(|room| room.name == label("studio")));
    // It stays out of the room that came back.
    all[1].resume().await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    assert_eq!(names(&all[0].status().await).len(), 1);
}
