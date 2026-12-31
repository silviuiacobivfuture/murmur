//! `murmur context`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{texts::*, *};
use murmur_proto::{ContextAsk, ContextOf, ContextWay, Failure, Reply, Request, Sender};

#[tokio::test]
async fn texts_are_shown_with_who_wrote_them() {
    for (line, parts) in [
        (
            vec![],
            vec![
                "The text for all of your agents",
                "The text of the room",
                "builder@desk",
            ],
        ),
        (
            vec!["show", "global"],
            vec!["The new text", "12 of 4000 characters, by you on desk"],
        ),
        (
            vec!["show", "room", "--versions"],
            vec!["bb-1", "The old text"],
        ),
        (vec!["show", "web@laptop"], vec!["does not show you"]),
        (
            vec!["show", "builder@desk", "--as-read"],
            vec!["How you work.\n<murmur-room", "| word for word"],
        ),
    ] {
        let mut world = World::new();
        let line: Vec<_> = ["context"].into_iter().chain(line).collect();
        assert_eq!(
            world.run(&line, telling(vec![])).await,
            0,
            "{}",
            world.err.text()
        );
        let text = world.out.text();
        for part in parts {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert_eq!(
            world.changes().len(),
            usize::from(line.contains(&"--as-read"))
        );
    }
}

#[tokio::test]
async fn a_text_is_written_put_back_and_proposed() {
    let set = |from, of| ContextAsk::Set {
        from,
        of,
        text: "Be brief".into(),
        over: None,
    };
    let api: ContextOf = ContextOf::Agent("builder@desk".parse().unwrap());
    let builder = Sender::Agent("builder".parse().unwrap());
    for (line, ask) in [
        (
            vec!["set", "global", "Be brief"],
            set(Sender::User, ContextOf::Global),
        ),
        (
            vec!["set", "builder@desk", "--file", "a.md"],
            set(Sender::User, api.clone()),
        ),
        (
            vec!["set", "room", "Be brief", "--as", "builder"],
            set(builder, ContextOf::Room),
        ),
        (
            vec!["back", "room", "--to", "bb-1"],
            ContextAsk::Back {
                of: ContextOf::Room,
                version: Some("bb-1".into()),
            },
        ),
        (
            vec![
                "propose",
                "web@laptop",
                "Be brief",
                "--why",
                "x",
                "--instead",
            ],
            ContextAsk::Propose {
                from: Sender::User,
                of: ContextOf::Agent("web@laptop".parse().unwrap()),
                way: ContextWay::Replace,
                text: "Be brief".into(),
                why: "x".into(),
            },
        ),
        (
            vec!["share", "builder@desk", "on"],
            ContextAsk::Share {
                agent: "builder@desk".parse().unwrap(),
                shared: true,
            },
        ),
        (
            vec!["subagents", "off"],
            ContextAsk::Subagents { on: false },
        ),
    ] {
        let mut world = World::new();
        std::fs::write(world.folder.path().join("a.md"), "Be brief\n").unwrap();
        let line: Vec<_> = ["context"].into_iter().chain(line).collect();
        assert_eq!(
            world.run(&line, telling(vec![])).await,
            0,
            "{}",
            world.err.text()
        );
        assert_eq!(asked(&world), [ask]);
        let waits = line.contains(&"--as") || line.contains(&"propose");
        assert_eq!(world.out.text().contains("Nothing has changed yet"), waits);
    }
    let mut world = World::new();
    assert_eq!(
        world
            .run(&["context", "set", "desk", "x"], telling(vec![]))
            .await,
        2
    );
    assert_eq!(asked(&world), []);
}

#[tokio::test]
async fn the_editor_writes_over_the_text_that_it_showed() {
    let mut world = World::new();
    world.person(&[]);
    editor(&mut world, "From the editor");
    assert_eq!(
        world
            .run(&["context", "edit", "global"], telling(vec![]))
            .await,
        0
    );
    let ask = ContextAsk::Set {
        from: Sender::User,
        of: ContextOf::Global,
        text: "From the editor".into(),
        over: Some("bb-2".into()),
    };
    assert_eq!(asked(&world), [ask]);

    // Somebody else wrote meanwhile, and the work is not lost.
    let mut world = World::new();
    world.person(&[]);
    editor(&mut world, "Not lost");
    let mut usual = telling(vec![]);
    let changed = move |request: &Request| match request {
        Request::Context(ContextAsk::Set { .. }) => Reply::Failed(Failure {
            code: "context.changed".into(),
            ..Failure::from(&murmur_proto::Refused::ChangeByHand)
        }),
        request => usual(request),
    };
    assert_eq!(world.run(&["context", "edit", "global"], changed).await, 1);
    let said = world.err.text();
    let path = said.split("still in ").nth(1).unwrap();
    let path = path.split(".md").next().unwrap().to_owned() + ".md";
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "Not lost\n");
    std::fs::remove_file(path).unwrap();

    // Nobody is there to type.
    let mut world = World::new();
    assert_ne!(
        world
            .run(&["context", "edit", "global"], telling(vec![]))
            .await,
        0
    );
    assert_eq!(asked(&world), []);
}

#[tokio::test]
async fn claude_helps_in_several_turns_and_only_the_human_saves() {
    let mut world = World::new();
    world.person(&["2", "shorter", "1"]);
    let line = ["context", "help-me", "room", "polite", "--facts"];
    assert_eq!(
        world.run(&line, telling(vec![])).await,
        0,
        "{}",
        world.err.text()
    );
    let asked = asked(&world);
    let [
        ContextAsk::Help(first),
        ContextAsk::Help(second),
        ContextAsk::Set { text, over, .. },
    ] = asked.as_slice()
    else {
        panic!("{asked:?}");
    };
    assert!(first.facts && !first.folder && first.turns.is_empty());
    assert_eq!(
        (first.text.as_str(), first.wish.as_str()),
        ("The new text", "polite")
    );
    assert_eq!((second.turns.len(), second.wish.as_str()), (1, "shorter"));
    assert_eq!(text, "The new text and polite and shorter");
    assert_eq!(over.as_deref(), Some("bb-2"));

    // A script gets the text, and nothing is saved.
    let mut world = World::new();
    assert_eq!(world.run(&line, telling(vec![])).await, 0);
    assert_eq!(world.out.text(), "The new text and polite\n");
    assert_eq!(asked_count(&world), 1);
}

fn asked_count(world: &World) -> usize {
    asked(world).len()
}
