//! `murmur backup`, `murmur restore` and `murmur machines lost`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

#[allow(dead_code)]
#[path = "../../murmur-web/tests/common/backups.rs"]
mod backups;

use backups::{ALONE, OLD, SECRET};
use common::*;
use murmur_proto::{BackupAsk, LoginAsk, LoginInfo, LoginReply, Reply, Request, RestoreHow};

const PASSWORD: &str = "correct horse";

fn daemon(request: &Request) -> Reply {
    match request {
        Request::Status => Reply::Status(status()),
        Request::Backup(ask) => backups::answer(ask, PASSWORD),
        Request::Login(LoginAsk::Rooms) => Reply::Login(LoginReply::Rooms { rooms: vec![] }),
        Request::Login(_) => Reply::Login(LoginReply::State(LoginInfo {
            has_password: true,
            logged_in: true,
            ..LoginInfo::default()
        })),
        _ => Reply::Done,
    }
}

fn asked(world: &World) -> Vec<BackupAsk> {
    let all = world.requests.lock().unwrap();
    let all = all.iter().filter_map(|request| match request {
        Request::Backup(ask) => Some(ask.clone()),
        _ => None,
    });
    all.collect()
}

fn assert_hidden(world: &World) {
    let said = world.out.text() + &world.err.text();
    for typed in [PASSWORD, SECRET] {
        assert!(!said.contains(typed), "{typed} in {said}");
    }
}

#[tokio::test]
async fn a_backup_says_what_is_in_it_and_where_it_is() {
    let mut world = World::new();
    world.stdin(&format!("{PASSWORD}\n{SECRET}\n"));
    let line = ["backup", "/media/stick", "--files", "--password-stdin"];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    let text = world.out.text();
    assert!(text.contains("/media/stick") && text.contains("It has 1 room, 40 log entries"));
    assert!(matches!(
        &asked(&world)[..],
        [BackupAsk::Make { files: true, secret, .. }] if secret.0 == SECRET
    ));
    assert_hidden(&world);
}

/// Also with the right passwords, and before anything is asked.
#[tokio::test]
async fn a_claude_gets_nothing_of_it() {
    for line in [
        &["backup"][..],
        &["backup", "list"],
        &["backup", "auto", "off"],
        &["restore", OLD, "--yes"],
        &["machines", "lost", "laptop", "--yes"],
    ] {
        let mut world = World::new();
        world.env.inside_claude = true;
        assert_ne!(world.run(line, daemon).await, 0, "{line:?}");
        assert!(asked(&world).is_empty(), "{line:?}");
    }
}

#[tokio::test]
async fn a_restore_shows_everything_before_it_asks() {
    let mut world = World::new();
    world.stdin(&format!("{PASSWORD}\n{SECRET}\n"));
    let line = ["restore", ALONE, "--password-stdin"];
    // Nobody can answer, and there is no `--yes`.
    assert_ne!(world.run(&line, daemon).await, 0);
    let text = world.out.text();
    for part in [
        "What is in the backup",
        "What it replaces on this machine",
        "What it cannot bring back",
        "api: /home/ann/api",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(matches!(&asked(&world)[..], [BackupAsk::Look { .. }]));
}

#[tokio::test]
async fn a_restore_names_each_machine_that_is_lost() {
    let mut world = World::new();
    world.stdin(&format!("{PASSWORD}\n{SECRET}\n"));
    let line = [
        "restore",
        OLD,
        "--lost",
        "laptop",
        "--machine",
        "desk",
        "--yes",
        "--password-stdin",
    ];
    assert_eq!(world.run(&line, daemon).await, 0, "{}", world.err.text());
    let asked = asked(&world);
    assert!(
        matches!(asked.last(), Some(BackupAsk::Restore { how: RestoreHow::Alone { lost }, .. })
            if lost.len() == 1 && lost[0].as_str() == "laptop"),
        "{asked:?}"
    );
    let said = world.out.text() + &world.err.text();
    assert!(said.contains("/home/ann/before.murmur-backup"), "{said}");
    assert!(
        said.contains("shop") && said.contains("invitation"),
        "{said}"
    );
    assert_hidden(&world);
}

#[tokio::test]
async fn a_wrong_password_of_the_backup_is_explained() {
    let mut world = World::new();
    world.stdin(&format!("{PASSWORD}\nsomething else\n"));
    let line = ["restore", OLD, "--yes", "--password-stdin"];
    assert_ne!(world.run(&line, daemon).await, 0);
    assert!(world.err.text().contains("backup.password"));
}

#[tokio::test]
async fn a_lost_machine_shows_what_only_it_has_before_the_question() {
    let mut world = World::new();
    world.stdin(&format!("{PASSWORD}\n"));
    let line = ["machines", "lost", "laptop", "--password-stdin"];
    assert_ne!(world.run(&line, daemon).await, 0);
    let text = world.out.text();
    for part in [
        "These rooms: garden",
        "The key of a Plane account",
        "What somebody who has it can still read",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(matches!(&asked(&world)[..], [BackupAsk::LookLost { .. }]));
}
