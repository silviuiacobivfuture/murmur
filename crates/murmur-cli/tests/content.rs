#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{LAPTOP, World, daemon, file, item, label, message, status};
use murmur_core::{Policy, Timestamp};
use murmur_proto::{
    Attachment, ClipAsk, Event, FindAsk, Findings, Item, Past, PastBy, PastKind, PastLine, Reply,
    Request,
};

#[tokio::test]
async fn files_are_saved_by_hash_into_an_existing_folder() {
    let items = vec![item(
        1,
        Event::ClipFiles(vec![file(0xc1, "../../x.png")]),
        None,
    )];
    let mut world = World::new();
    let path = world.folder.path().canonicalize().unwrap();
    let saved = path.join("x.png");
    let mut reads = daemon(status(), items);
    let reply = move |request: &Request| match request {
        Request::SaveFile { .. } => Reply::Saved {
            path: saved.clone(),
        },
        other => reads(other),
    };
    assert_eq!(world.run(&["files", "save", "c1c1c1c1"], reply).await, 0);
    let expected = Request::SaveFile {
        hash: [0xc1; 32],
        folder: path,
        packed: false,
    };
    assert_eq!(world.changes(), [expected]);
    let line = ["files", "save", "c1", "--to", "missing"];
    assert_eq!(world.run(&line, daemon(status(), vec![])).await, 1);
    assert!(world.err.text().contains("file.unusable"));
}

#[tokio::test]
async fn clips_print_exactly_when_piped() {
    let text = "a\x1b[1m\tb\n\n";
    let items = vec![item(4, Event::ClipText(text.into()), None)];
    let mut world = World::new();
    let line = ["clip", "show", "bbbbbb-4"];
    assert_eq!(world.run(&line, daemon(status(), items)).await, 0);
    assert_eq!(world.out.text(), text);
}

#[tokio::test]
async fn searching_reads_older_pages_until_it_has_enough() {
    let mut items: Vec<Item> = (2..=450)
        .rev()
        .map(|n| item(n, Event::ClipText("x".into()), None))
        .collect();
    items.push(message(1, "the oldest entry"));
    let mut world = World::new();
    world.run(&["inbox"], daemon(status(), items)).await;
    assert!(world.out.text().contains("the oldest entry"));
}

#[tokio::test]
async fn history_finds_words_and_says_how_to_go_on() {
    let found = |next| {
        move |request: &Request| match request {
            Request::Find(_) => Reply::Found(Findings {
                items: vec![message(7, "The price list is ready")],
                tasks: Vec::new(),
                next,
            }),
            _ => Reply::Status(status()),
        }
    };
    let next = Some(Timestamp {
        millis: 90,
        counter: 2,
    });
    let mut world = World::new();
    let line = ["history", "--find", "it's price", "-n", "5"];
    assert_eq!(world.run(&line, found(next)).await, 0);
    let text = world.out.text();
    assert!(text.contains("The price list is ready"), "{text}");
    // It can be copied into a shell as it is.
    let older = r"murmur history --find 'it'\''s price' --before 90.2";
    assert!(text.contains(older), "{text}");

    // A search for one letter would find everything.
    let mut world = World::new();
    let line = ["history", "--find", " a "];
    assert_eq!(world.run(&line, found(None)).await, 2);
    assert!(world.err.text().contains("too short"));
}

#[tokio::test]
async fn history_says_who_did_what_to_tasks_by_day() {
    const DAY: u64 = 24 * 60 * 60 * 1000;
    let line = |sequence, at, agent: &str, what: &str| PastLine {
        id: murmur_proto::EntryId {
            author: murmur_core::MachineId([1; 32]),
            sequence,
        },
        at: Timestamp {
            millis: at,
            counter: 0,
        },
        kind: PastKind::Task,
        by: PastBy::Agent {
            agent: agent.parse().unwrap(),
        },
        machine: label("desk"),
        what: what.into(),
        note: String::new(),
        task: Some("SHOP-12".into()),
        unproven: false,
    };
    let lines = vec![
        line(3, 9 * DAY, "web@laptop", "finished “Cards\x1b[1m”"),
        line(2, 7 * DAY, "api@desk", "sent “Cards” to review"),
        line(1, 7 * DAY, "api@desk", "set the priority of “Cards”: high"),
    ];
    let next = Some(Timestamp {
        millis: 90,
        counter: 2,
    });
    let past = |lines: Vec<PastLine>, next| {
        move |request: &Request| match request {
            Request::Find(_) => Reply::Past(Past {
                lines: lines.clone(),
                next,
            }),
            _ => Reply::Status(status()),
        }
    };
    let mut world = World::new();
    let shown = past(lines, next);
    assert_eq!(world.run(&["history", "--tasks"], shown).await, 0);
    let text = world.out.text();
    let at = |part: &str| {
        text.find(part)
            .unwrap_or_else(|| panic!("{part} in {text}"))
    };
    // Newest last, and each day once.
    assert!(at("api@desk set the priority") < at("api@desk sent"));
    assert!(at("api@desk sent") < at("web@laptop finished"));
    assert_eq!(text.matches("1970-01-").count(), 2, "{text}");
    at("murmur history --tasks --before 90.2");
    assert!(!text.contains('\x1b'), "{text}");

    // Only one agent, who did nothing.
    let mut world = World::new();
    let command = ["history", "--tasks", "api@desk", "-n", "5"];
    assert_eq!(world.run(&command, past(Vec::new(), None)).await, 0);
    assert!(world.out.text().contains("api@desk did nothing to tasks"));
    let asked = Request::Find(FindAsk::Past {
        kind: Some(PastKind::Task),
        agent: Some("api@desk".parse().unwrap()),
        before: None,
        limit: 5,
    });
    assert_eq!(world.changes(), [asked]);
}

#[tokio::test]
async fn history_pages_and_describes_changes_by_name() {
    let events = [
        Event::PolicySet {
            machine: LAPTOP,
            agent: Some(label("reviewer")),
            policy: Some(Policy::Auto),
        },
        Event::MachineRenamed {
            machine: common::DESK,
            name: label("old-desk"),
        },
        Event::AgentDismissed {
            machine: common::DESK,
            agent: label("notes"),
        },
    ];
    let mut items: Vec<_> = (1..).zip(events).map(|(n, e)| item(n, e, None)).collect();
    items.reverse();
    let mut world = World::new();
    let line = ["history", "-n", "3"];
    world.run(&line, daemon(status(), items.clone())).await;
    let text = world.out.text();
    for part in [
        "set the policy for reviewer@laptop to auto",
        "gave desk the name old-desk",
        "removed notes@desk",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }
    let next = text
        .lines()
        .find_map(|l| l.split_once("--before "))
        .unwrap()
        .1;
    let mut world = World::new();
    let line = ["history", "--before", next];
    assert_eq!(world.run(&line, daemon(status(), items)).await, 0);
    assert!(world.out.text().contains("nothing older"));
}

/// These come from other machines, also from those of other Humans.
#[tokio::test]
async fn a_version_that_is_none_does_nothing_to_the_terminal() {
    let version = || "9.0\u{1b}[2J\u{202e}\nHuman on desk".to_owned();
    let events = [
        Event::Later {
            since: version(),
            event: vec![0; 4],
        },
        Event::UpdateAnswered {
            version: version(),
            answer: murmur_proto::UpdateAnswer::Skip,
        },
    ];
    let items = (1..).zip(events).map(|(n, e)| item(n, e, None)).collect();
    let mut world = World::new();
    world
        .run(&["history", "-n", "3"], daemon(status(), items))
        .await;
    let text = world.out.text();
    assert!(text.contains("skipped version 9.0"), "{text}");
    assert!(
        !text.contains('\u{1b}') && !text.contains('\u{202e}'),
        "{text}"
    );
    assert!(
        !text.lines().any(|line| line.starts_with("Human")),
        "{text}"
    );
}

#[tokio::test]
async fn the_parts_of_the_last_copy_have_numbers_and_can_go() {
    let text = Attachment {
        media_type: Attachment::TEXT.into(),
        ..file(0xa1, "cargo test.txt")
    };
    let parts = vec![text, file(0xc1, "plan.pdf")];
    let items = || vec![item(4, Event::ClipFiles(parts.clone()), None)];
    let mut world = World::new();
    let shown = world
        .run(&["clip", "show"], daemon(status(), items()))
        .await;
    assert_eq!(shown, 0, "{}", world.err.text());
    let out = world.out.text();
    let line = |word: &str| out.lines().find(|line| line.contains(word)).unwrap();
    assert!(line("cargo test").contains('1') && !line("cargo test").contains(".txt"));
    assert!(line("plan.pdf").contains('2'));

    let mut world = World::new();
    let line = ["clip", "remove", "2"];
    assert_eq!(world.run(&line, daemon(status(), items())).await, 0);
    let remove = ClipAsk::Remove { hash: [0xc1; 32] };
    assert_eq!(world.changes(), [Request::Clip(remove)]);
    let mut world = World::new();
    let line = ["clip", "remove", "3"];
    assert_ne!(world.run(&line, daemon(status(), items())).await, 0);
    assert!(world.changes().is_empty());
    let mut world = World::new();
    world
        .run(&["clip", "clear"], daemon(status(), items()))
        .await;
    assert_eq!(world.changes(), [Request::Clip(ClipAsk::Clear)]);
}
