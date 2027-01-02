//! What the guide shows comes from the machines, and what the Human left out stays so.

use std::sync::Arc;

use murmur_daemon::FindTools;
use murmur_proto::*;

use crate::common::{Addresses, Machine, pair};
use crate::daemons::message;

fn has(claude: ClaudeThere) -> Option<FindTools> {
    let tools = Tools {
        claude,
        keys: Some(false),
    };
    Some(Arc::new(move || tools))
}

fn mark(status: &Status, step: Step) -> GuideMark {
    let steps = Guide::of(status).unwrap().steps;
    steps.iter().find(|one| one.step == step).unwrap().mark
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_tells_the_others_what_its_claude_needs() {
    let (a, mut b) = pair().await;
    b.stop().await;
    b.tools = has(ClaudeThere::NoPlugin);
    b.resume().await;
    a.until("the other machine told it", |status| {
        let beta = status.machines.iter().find(|one| !one.is_this).unwrap();
        let tools = beta.facts.as_ref().and_then(|facts| facts.tools);
        tools.is_some_and(|tools| tools.claude == ClaudeThere::NoPlugin)
    })
    .await;
    let status = a.status().await;
    assert_eq!(mark(&status, Step::Machines), GuideMark::Done);
    assert_eq!(mark(&status, Step::Talk), GuideMark::Now);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_guide_follows_the_room_and_keeps_what_is_left_out() {
    let mut a = Machine::start(&Addresses::default()).await;
    // Without a room there are the three steps, and the room is next.
    let status = a.status().await;
    assert_eq!(Guide::of(&status).unwrap().steps.len(), 3);
    assert_eq!(mark(&status, Step::Room), GuideMark::Now);
    a.create("alpha").await;
    let status = a.status().await;
    assert_eq!(mark(&status, Step::Room), GuideMark::Done);
    assert_eq!(mark(&status, Step::Talk), GuideMark::Now);
    assert_eq!(mark(&status, Step::Machines), GuideMark::Optional);
    assert!(Guide::of(&status).unwrap().is_on_home());

    // A step that a room needs cannot be left out.
    let ask = Request::Arrange(ArrangeAsk::SetGuide {
        hidden: true,
        skipped: vec![Step::Keys, Step::Machines, Step::Talk, Step::Keys],
    });
    a.ask(ask).await.unwrap();
    a.stop().await;
    a.resume().await;
    let facts = a.status().await.guide.unwrap();
    assert!(facts.hidden && !facts.talked);
    assert_eq!(facts.skipped, [Step::Machines, Step::Keys]);

    a.enable("sa", "One").await;
    a.enable("sb", "Two").await;
    let status = a.status().await;
    assert_eq!(mark(&status, Step::Agents), GuideMark::Done);
    let from = Sender::Agent("one".parse().unwrap());
    let send = message(from, "two@alpha", "hello");
    a.ask(send).await.unwrap();
    let status = a.status().await;
    assert!(status.guide.as_ref().unwrap().talked);
    assert!(Guide::of(&status).unwrap().is_ready);
}
