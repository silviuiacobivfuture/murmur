//! The files with instructions of an agent, such as `CLAUDE.md`. Who can write into them
//! decides what a Claude does, so only the Human can, with the password.

use std::fs;

use murmur_proto::{ClaudeChange, DriveAsk, DriveReply, MemoryFile, Request, Secret};

use super::{
    control::{on_beta, open},
    drive::{PIN, drive},
    drive_servers::{Shop, change, parts, request},
};
use crate::common::{Machine, PASSWORD, pair};

const WHO: &str = "one@alpha";

fn read(agent: &str, file: MemoryFile) -> Request {
    let agent = agent.parse().unwrap();
    Request::Drive(DriveAsk::Memory { agent, file })
}

fn write(text: &str, over: Option<String>) -> ClaudeChange {
    ClaudeChange::PutMemory {
        file: MemoryFile::Project,
        text: Secret(text.into()),
        over,
    }
}

async fn text(machine: &Machine, file: MemoryFile) -> (String, Option<String>) {
    match drive(machine.ask(read(WHO, file)).await.unwrap()) {
        DriveReply::Memory { text, mark, .. } => (text, mark),
        other => panic!("unexpected {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_is_listed_read_and_written_with_the_password() {
    let (mut a, _b) = pair().await;
    let _shop = Shop::open(&mut a, "s1").await;
    let path = a.folder.path().join("shop/CLAUDE.md");
    fs::write(&path, "Use tabs.\n").unwrap();
    let DriveReply::Parts(found) = drive(a.ask(parts(WHO)).await.unwrap()) else {
        panic!("no list");
    };
    let sizes: Vec<_> = found
        .memory
        .iter()
        .map(|one| (one.file, one.bytes))
        .collect();
    assert!(sizes.contains(&(MemoryFile::Project, Some(10))));
    assert!(sizes.contains(&(MemoryFile::Local, None)));
    assert_eq!(text(&a, MemoryFile::Local).await, (String::new(), None));

    let (before, mark) = text(&a, MemoryFile::Project).await;
    assert_eq!(before, "Use tabs.\n");
    let wish = || write("Use spaces.\n", mark.clone());
    let asked = drive(a.ask(change(WHO, wish(), None)).await.unwrap());
    assert!(matches!(asked, DriveReply::Asks { password: true, .. }));
    // The PIN is not enough, and neither is a wrong password.
    assert_eq!(
        a.code(change(WHO, wish(), Some(None))).await,
        "parts.password"
    );
    assert!(
        a.ask(change(WHO, wish(), Some(Some("wrong"))))
            .await
            .is_err()
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "Use tabs.\n");

    let done = a.ask(change(WHO, wish(), Some(Some(PASSWORD)))).await;
    let DriveReply::Changed { restart: true, .. } = drive(done.unwrap()) else {
        panic!("not changed");
    };
    assert_eq!(fs::read_to_string(&path).unwrap(), "Use spaces.\n");
}

#[tokio::test(flavor = "multi_thread")]
async fn what_somebody_wrote_meanwhile_is_never_lost() {
    let (mut a, _b) = pair().await;
    let _shop = Shop::open(&mut a, "s1").await;
    let path = a.folder.path().join("shop/CLAUDE.md");
    fs::write(&path, "one").unwrap();
    let (_, mark) = text(&a, MemoryFile::Project).await;
    fs::write(&path, "two").unwrap();
    for over in [mark, None] {
        for yes in [None, Some(Some(PASSWORD))] {
            let wish = change(WHO, write("three", over.clone()), yes);
            assert_eq!(a.code(wish).await, "parts.outdated");
        }
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
}

/// It would tell itself, and every other Claude of the Human, what to do.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_of_an_agent_neither_reads_nor_writes_them() {
    let (mut a, _b) = pair().await;
    let _shop = Shop::open(&mut a, "s1").await;
    a.set_pin(None, Some(PIN)).await;
    for ask in [
        read(WHO, MemoryFile::All),
        read(WHO, MemoryFile::Project),
        change(WHO, write("x", None), None),
        change(WHO, write("x", None), Some(Some(PASSWORD))),
    ] {
        let refused = a.ask_once(&[&ask]).await.unwrap_err().failure().code;
        assert_eq!(refused, "control.locked", "{ask:?}");
        assert!(ask.command().is_none());
    }
    assert!(!a.folder.path().join("shop/CLAUDE.md").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_of_another_machine_needs_the_password_there() {
    let (a, mut b, mut human) = open().await;
    let _shop = Shop::open(&mut b, "s1").await;
    let path = b.folder.path().join("shop/CLAUDE.md");
    fs::write(&path, "one").unwrap();
    a.until("the agent", |status| {
        let mut all = status.machines.iter();
        all.any(|one| one.online && !one.agents.is_empty())
    })
    .await;
    let far = "one@beta";
    let found = request(&mut human, read(far, MemoryFile::Project)).await;
    let DriveReply::Memory { text, mark, .. } = drive(found.unwrap()) else {
        panic!("no text");
    };
    assert_eq!(text, "one");
    let wish = |password| change(far, write("two", mark.clone()), Some(password));
    for ask in [wish(None), on_beta(wish(Some(PASSWORD)))] {
        let refused = request(&mut human, ask).await;
        assert_eq!(refused.unwrap_err(), "parts.password");
    }
    assert_eq!(fs::read_to_string(&path).unwrap(), "one");
    request(&mut human, wish(Some(PASSWORD))).await.unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "two");
}
