//! Proposals for texts, below `murmur requests`.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{texts::*, *};
use murmur_proto::{ContextAnswer, ContextAsk, ContextEnd, ContextProposal, ContextWay};

#[tokio::test]
async fn a_proposal_of_another_human_is_shown_and_answered() {
    let open = || telling(vec![proposal(ContextWay::Add)]);
    let mut world = World::new();
    assert_eq!(world.run(&["requests"], open()).await, 0);
    let text = world.out.text();
    for part in [
        "ana wants to add to the text of builder@desk",
        "Write in English",
        "I read nothing else",
        "The whole text after a yes:",
        "--edit",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    let id = "cccccc-4";
    let accept = |text: Option<&str>, note: &str| ContextAsk::Accept {
        id: proposal(ContextWay::Add).id,
        over: "bb-2".into(),
        text: text.map(Into::into),
        note: note.into(),
    };
    let mut world = World::new();
    world.person(&["y"]);
    assert_eq!(
        world.run(&["requests", "accept", id], open()).await,
        0,
        "{}",
        world.err.text()
    );
    assert_eq!(asked(&world), [accept(None, "")]);

    let mut world = World::new();
    world.person(&["y"]);
    editor(&mut world, "Mine");
    let line = ["requests", "accept", id, "--edit", "--note", "nearly"];
    assert_eq!(world.run(&line, open()).await, 0, "{}", world.err.text());
    assert_eq!(asked(&world), [accept(Some("Mine"), "nearly")]);

    // Neither a script nor an agent says yes.
    let mut world = World::new();
    assert_ne!(world.run(&["requests", "accept", id], open()).await, 0);
    assert_eq!(asked(&world), []);

    let mut world = World::new();
    let line = ["requests", "deny", id, "Not now"];
    assert_eq!(world.run(&line, open()).await, 0, "{}", world.err.text());
    let id = proposal(ContextWay::Add).id;
    let note = "Not now".into();
    assert_eq!(asked(&world), [ContextAsk::Refuse { id, note }]);
}

#[tokio::test]
async fn an_answer_is_shown_until_it_is_put_away() {
    let answered = ContextProposal {
        human: None,
        is_yours: false,
        now: None,
        result: None,
        answer: Some(ContextAnswer {
            how: ContextEnd::Refused,
            note: "It has enough to do".into(),
            at: 0,
        }),
        ..proposal(ContextWay::Replace)
    };
    let mut world = World::new();
    assert_eq!(
        world
            .run(&["requests"], telling(vec![answered.clone()]))
            .await,
        0
    );
    let text = world.out.text();
    assert!(text.contains("Refused. It has enough to do"), "{text}");
    let mut world = World::new();
    let line = ["requests", "withdraw", "cccccc-4"];
    assert_eq!(world.run(&line, telling(vec![answered])).await, 0);
    let id = proposal(ContextWay::Add).id;
    assert_eq!(asked(&world), [ContextAsk::Seen { id }]);
}
