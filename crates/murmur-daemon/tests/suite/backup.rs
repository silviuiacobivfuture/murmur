//! A backup of a real daemon that comes back, on machines that are there and that are not.

use std::{collections::BTreeSet, fs, time::Duration};

use murmur_proto::{AutoBackup, BackupAsk, BackupReply, Request, RoomFate};

use crate::common::{backups::*, *};

/// Everything is lost: the room, the settings and the history go on, on a new machine.
async fn all_are_lost(count: usize) {
    let mut all = household(count).await;
    let before = kept(&all[0]).await;
    let made = all[0].save("all", false).await;
    assert_eq!(made.has.machines.len(), count);
    for machine in &mut all {
        machine.stop().await;
    }
    let new = Machine::start(&all[0].addresses).await;
    let preview = new.look_into(&made.file, SECRET).await.unwrap();
    assert_eq!(preview.rooms, [RoomFate::Back]);
    assert!(preview.there.is_none(), "{preview:?}");
    // Looking changed nothing.
    assert!(new.status().await.room.is_none());
    let restored = new.bring_back(&made.file, "desk", alone(&[])).await;
    let restored = restored.unwrap();
    assert!(restored.before.is_none());
    let left: Vec<_> = restored
        .no_folder
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(left, ["ghost"]);
    let status = new.until_back(&before).await;
    assert_eq!(names(&status), BTreeSet::from(["desk".to_owned()]));
    let own = &status.machines[0];
    assert!(own.agents.iter().any(|one| one.name.as_str() == "api"));
    assert!(own.agents.iter().all(|one| one.name.as_str() != "ghost"));
    assert_eq!(kept(&new).await, before);
    // Those of before come back, and are in another room now.
    for machine in &mut all {
        machine.resume().await;
    }
    tokio::time::sleep(Duration::from_secs(2)).await;
    wants(&new, "After the restore").await;
    for machine in &all {
        let status = machine.status().await;
        assert_eq!(status.settings.purpose.text, "Sell books");
        assert!(!names(&status).contains("desk"), "{:?}", names(&status));
    }
    assert_eq!(names(&new.status().await).len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn one_machine_comes_back_on_a_new_computer() {
    all_are_lost(1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn three_machines_are_lost_and_one_goes_on() {
    all_are_lost(3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn six_machines_are_lost_and_one_goes_on() {
    all_are_lost(6).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_can_join_the_room_that_came_back() {
    let mut all = household(1).await;
    let before = kept(&all[0]).await;
    let made = all[0].save("one", false).await;
    all[0].stop().await;
    // The old one is not at its address any more.
    let addresses = Addresses::default();
    let new = Machine::start(&addresses).await;
    new.bring_back(&made.file, "desk", alone(&[]))
        .await
        .unwrap();
    new.until_back(&before).await;
    let next = Machine::start(&addresses).await;
    next.join("laptop", PASSWORD).await.unwrap();
    next.until("both", all_online(2)).await;
    let text = |status: &murmur_proto::Status| status.settings.purpose.text == "Sell books";
    next.until("the purpose", text).await;
}

/// Its disk broke. The others have what is newer, so the room comes from them.
async fn one_is_lost(count: usize) {
    let mut all = household(count).await;
    let made = all[0].save("old", false).await;
    wants(&all[0], "Sell more books").await;
    writes(&all[0], "api@alpha", 2).await;
    let newer = |status: &murmur_proto::Status| status.settings.purpose.text == "Sell more books";
    for machine in &all {
        machine.until("what is newer", newer).await;
    }
    let before = kept(&all[1]).await;
    all[0].stop().await;
    let new = Machine::start(&all[1].addresses).await;
    let preview = new.look_into(&made.file, SECRET).await.unwrap();
    let there = preview.there.expect("the others answer");
    assert!(there.machines.contains(&label("beta")));
    // Nothing comes back beside them by mistake.
    let refused = new.bring_back(&made.file, "desk", alone(&["beta"])).await;
    let code = refused.unwrap_err();
    assert_eq!(code, "backup.still_there");
    assert!(new.status().await.room.is_none());
    let wrong = new.bring_back(
        &made.file,
        "desk",
        through(there.address, "a wrong password"),
    );
    assert_eq!(wrong.await.unwrap_err(), "pair.rejected");
    let way = through(there.address, PASSWORD);
    new.bring_back(&made.file, "desk", way).await.unwrap();
    new.until_back(&before).await;
    let status = new.until_again("the others", |status| {
        names(status).contains("desk") && names(status).contains("beta")
    });
    status.await;
    assert_eq!(kept(&new).await.purpose, "Sell more books");
    // The one that broke is taken out, and stays out.
    let lost = BackupAsk::Lost {
        machine: label("alpha"),
        password: secret(PASSWORD),
    };
    all[1].backup(lost).await.unwrap();
    for machine in all[1..].iter().chain([&new]) {
        let is_out = |status: &murmur_proto::Status| !names(status).contains("alpha");
        machine.until_again("alpha is out", is_out).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_three_is_lost_and_comes_back_through_another() {
    one_is_lost(3).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn one_of_six_is_lost_and_comes_back_through_another() {
    one_is_lost(6).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_that_is_restored_twice_finds_the_first_one() {
    let mut all = household(1).await;
    let before = kept(&all[0]).await;
    let made = all[0].save("twice", false).await;
    all[0].stop().await;
    let first = Machine::start(&all[0].addresses).await;
    first
        .bring_back(&made.file, "desk", alone(&[]))
        .await
        .unwrap();
    first.until_back(&before).await;
    let second = Machine::start(&all[0].addresses).await;
    let code = second.bring_back(&made.file, "studio", alone(&[])).await;
    assert_eq!(code.unwrap_err(), "backup.still_there");
    let preview = second.look_into(&made.file, SECRET).await.unwrap();
    let way = through(preview.there.unwrap().address, PASSWORD);
    second.bring_back(&made.file, "studio", way).await.unwrap();
    for machine in [&first, &second] {
        machine.until_again("both", all_online(2)).await;
    }
}

/// The state from before is kept, with a room that the backup does not know.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_there_is_in_a_backup_first_and_rooms_here_stay() {
    let all = household(1).await;
    let made = all[0].save("early", false).await;
    wants(&all[0], "What is newer").await;
    another_room(&all[0], "studio", "alpha").await;
    let preview = all[0].look_into(&made.file, SECRET).await.unwrap();
    assert_eq!(preview.rooms, [RoomFate::Stays]);
    let restored = all[0].bring_back(&made.file, "alpha", alone(&[])).await;
    let before = restored.unwrap().before.expect("a backup of before");
    let has_both = |status: &murmur_proto::Status| status.rooms.len() == 2;
    all[0].until_again("both rooms", has_both).await;
    all[0].logs_in().await;
    // The backup of before has everything that was here at that time.
    let preview = all[0].look_into(&before, SECRET).await.unwrap();
    let names: BTreeSet<_> = preview
        .has
        .rooms
        .iter()
        .map(|one| one.name.as_str())
        .collect();
    assert_eq!(names, BTreeSet::from(["home", "studio"]));
}

#[tokio::test(flavor = "multi_thread")]
async fn files_come_back_only_if_they_were_asked_for() {
    let mut all = household(1).await;
    let path = all[0].folder.path().join("list.txt");
    fs::write(&path, "the price list").unwrap();
    let copy = Request::CopyFiles { files: vec![path] };
    all[0].ask(copy).await.unwrap();
    let before = kept(&all[0]).await;
    let (without, with) = (all[0].save("a", false).await, all[0].save("b", true).await);
    assert_eq!((without.has.files, with.has.files), (None, Some(1)));
    all[0].stop().await;
    for (made, count) in [(without, 0), (with, 1)] {
        let new = Machine::start(&Addresses::default()).await;
        new.bring_back(&made.file, "desk", alone(&[]))
            .await
            .unwrap();
        new.until_back(&before).await;
        assert_eq!(stored(&new.folder.path().join("data/rooms")), count);
    }
}

/// How many files are in folders called `files`.
fn stored(folder: &std::path::Path) -> usize {
    let Ok(all) = fs::read_dir(folder) else {
        return 0;
    };
    all.flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| match path.ends_with("files") {
            true => fs::read_dir(path)
                .unwrap()
                .flatten()
                .filter(|one| one.path().is_file())
                .count(),
            false => stored(&path),
        })
        .sum()
}

#[tokio::test(flavor = "multi_thread")]
async fn automatic_ones_are_made_and_are_also_on_the_other_machine() {
    let mut all = household(2).await;
    for machine in &mut all {
        machine.stop().await;
        machine.timing.backup = Duration::from_secs(12);
        machine.resume().await;
    }
    for machine in &all {
        machine.until("both online", all_online(2)).await;
    }
    let settings = AutoBackup {
        on: true,
        copies: true,
        ..AutoBackup::default()
    };
    let auto = |secret| BackupAsk::Auto {
        settings: settings.clone(),
        secret,
        password: murmur_proto::Secret(PASSWORD.into()),
    };
    let code = all[0].backup(auto(None)).await.unwrap_err();
    assert_eq!(code, "backup.no_password");
    let on = all[0].backup(auto(Some(secret(SECRET)))).await.unwrap();
    assert!(matches!(on, BackupReply::State(state) if state.auto.on && state.has_secret));
    let copied = async {
        loop {
            let there = all[1].backups().await.files;
            if let Some(copy) = there.iter().find(|file| file.of == Some(label("alpha"))) {
                return copy.clone();
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    let copy = tokio::time::timeout(PATIENCE, copied).await.unwrap();
    let here = all[0].backups().await;
    assert!(here.last.is_some() && here.problem.is_none(), "{here:?}");
    // Nobody there can open it without its password.
    let code = all[1].look_into(&copy.file, PASSWORD).await.unwrap_err();
    assert_eq!(code, "backup.password");
    let preview = all[1].look_into(&copy.file, SECRET).await.unwrap();
    assert_eq!(preview.has.machine, label("alpha"));
}

/// The disk of the backups is not connected. That is a warning with its reason.
#[tokio::test(flavor = "multi_thread")]
async fn an_automatic_one_that_fails_says_why_and_goes_on_later() {
    let mut a = household(1).await.remove(0);
    a.stop().await;
    a.timing.backup = Duration::from_secs(6);
    a.resume().await;
    let folder = a.folder.path().join("stick");
    fs::create_dir(&folder).unwrap();
    let auto = BackupAsk::Auto {
        settings: AutoBackup {
            on: true,
            folder: Some(folder.clone()),
            ..AutoBackup::default()
        },
        secret: Some(secret(SECRET)),
        password: secret(PASSWORD),
    };
    a.backup(auto).await.unwrap();
    let until = async |what: &str, done: fn(&murmur_proto::BackupState) -> bool| {
        for _ in 0..600 {
            let state = a.backups().await;
            if done(&state) {
                return state;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        panic!("never happened: {what}");
    };
    until("the first one", |state| state.last.is_some()).await;
    fs::rename(&folder, a.folder.path().join("away")).unwrap();
    let state = until("the problem", |state| state.problem.is_some()).await;
    assert_eq!(state.problem.unwrap().code, "backup.folder");
    fs::rename(a.folder.path().join("away"), &folder).unwrap();
    until("it works again", |state| state.problem.is_none()).await;
}
