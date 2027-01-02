//! The files with instructions of an agent, and its skills, in the terminal.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::World;
use murmur_proto::{
    AgentCommand, AgentState, ClaudeChange, ClaudeParts, CommandSource, DriveAsk, DriveReply,
    MemoryFile, MemoryInfo, Reply, Request, Secret, Usable,
};

const API: &str = "api@laptop";

fn machine(request: &Request) -> Reply {
    let Request::Drive(ask) = request else {
        return Reply::Done;
    };
    let command = |name: &str, source| AgentCommand {
        name: name.into(),
        about: "Checks it".into(),
        source,
        usable: Usable::Runs,
        screen: None,
    };
    Reply::Drive(match ask {
        DriveAsk::Look { .. } => DriveReply::State(Box::new(AgentState {
            commands: vec![
                command("compact", CommandSource::BuiltIn),
                command("release", CommandSource::Own),
                command("shop:prices", CommandSource::Plugin),
            ],
            ..AgentState::default()
        })),
        DriveAsk::Parts { .. } => DriveReply::Parts(Box::new(ClaudeParts {
            memory: vec![
                MemoryInfo {
                    file: MemoryFile::Project,
                    path: "/w/shop/CLAUDE.md".into(),
                    bytes: Some(10),
                },
                MemoryInfo {
                    file: MemoryFile::Local,
                    path: "/w/shop/CLAUDE.local.md".into(),
                    bytes: None,
                },
            ],
            ..ClaudeParts::default()
        })),
        DriveAsk::Memory { .. } => DriveReply::Memory {
            text: "Use tabs.\n".into(),
            mark: Some("m1".into()),
            path: "/w/shop/CLAUDE.md".into(),
        },
        DriveAsk::Change {
            change,
            sure: false,
            ..
        } => DriveReply::Asks {
            lines: change.effects(),
            password: change.needs_password(),
        },
        _ => DriveReply::Changed {
            text: "Done.".into(),
            restart: true,
        },
    })
}

fn saved(world: &World) -> Vec<ClaudeChange> {
    let all = world.changes().into_iter();
    all.filter_map(|request| match request {
        Request::Drive(DriveAsk::Change {
            change, sure: true, ..
        }) => Some(*change),
        _ => None,
    })
    .collect()
}

#[tokio::test]
async fn the_files_are_listed_and_one_is_shown() {
    for line in [
        vec!["agents", "memory", API],
        vec!["agents", "run", API, "/memory"],
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&line, machine).await, 0);
        let shown = world.out.text();
        for word in ["project", "10 bytes", "local", "not there"] {
            assert!(shown.contains(word), "{word}: {shown}");
        }
    }
    let mut world = World::new();
    let line = ["agents", "memory", API, "project"];
    assert_eq!(world.run(&line, machine).await, 0);
    assert!(world.out.text().contains("Use tabs."));
}

#[tokio::test]
async fn a_file_is_saved_over_the_text_that_was_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("new.md");
    let line = ["agents", "memory", API, "project", "--file"];
    let line = [&line[..], &[path.to_str().unwrap()]].concat();
    std::fs::write(&path, "Use spaces.\n").unwrap();
    let mut world = World::new();
    world.person(&["y"]);
    world.pins(&["the password"]);
    assert_eq!(world.run(&line, machine).await, 0, "{}", world.err.text());
    let wanted = ClaudeChange::PutMemory {
        file: MemoryFile::Project,
        text: Secret("Use spaces.\n".into()),
        over: Some("m1".into()),
    };
    assert_eq!(saved(&world), [wanted]);

    // The same text needs neither a yes nor the password.
    std::fs::write(&path, "Use tabs.\n").unwrap();
    let mut world = World::new();
    assert_eq!(world.run(&line, machine).await, 0);
    assert!(saved(&world).is_empty());
}

#[tokio::test]
async fn the_skills_are_those_that_claude_code_does_not_bring() {
    for line in [
        vec!["agents", "skills", API],
        vec!["agents", "run", API, "/skills"],
    ] {
        let mut world = World::new();
        assert_eq!(world.run(&line, machine).await, 0);
        let shown = world.out.text();
        assert!(shown.contains("/release") && shown.contains("/shop:prices"));
        assert!(!shown.contains("/compact"));
    }
}
