//! Who gets a message that the Human wrote without an address.

use murmur_core::Policy;
use murmur_proto::*;

use super::rooms::with;
use crate::common::{claude::*, *};

fn find(text: &str) -> Request {
    Request::Route(RouteAsk::Find {
        text: text.into(),
        files: vec!["plan.pdf".into()],
    })
}

async fn routed(machine: &Machine, text: &str) -> Routed {
    match machine.ask(find(text)).await.unwrap() {
        Reply::Routed(routed) => routed,
        other => panic!("unexpected {other:?}"),
    }
}

fn choice(places: &str, sure: bool) -> String {
    format!(r#"{{"structured_output":{{"places":{places},"sure":{sure}}}}}"#)
}

fn named(routed: &Routed) -> Vec<String> {
    let name = |place: &RoutePlace| format!("{} {}", place.room_name, place.to);
    routed.places.iter().map(name).collect()
}

/// `alpha` with `one` in `home`, which leads, and `two` in the room `own`. `beta` is in
/// `home` with `three`.
async fn rooms() -> (Machine, Machine, Claude) {
    let (mut a, b) = pair().await;
    let claude = Claude::install(&mut a, quick()).await;
    a.enable("s-one", "one").await;
    // Else the first agent of `beta` could become it.
    for machine in [&a, &b] {
        machine
            .until("a lead", |status| status.lead.is_some())
            .await;
    }
    b.enable("s-three", "three").await;
    a.until("three", |status| {
        let mut all = status.machines.iter().flat_map(|machine| &machine.agents);
        all.any(|agent| agent.name.as_str() == "three")
    })
    .await;
    let create = Request::CreateRoom {
        room: "own".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: true,
        pin: FirstPin::None,
    };
    a.ask(create).await.unwrap();
    let enable = Request::EnableAgent {
        claude_session: "s-two".into(),
        name: None,
        title: Some("two".into()),
        folder: "/shop".into(),
        switch: false,
    };
    with(&a, "own").await.request(&enable).await.unwrap();
    (a, b, claude)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_finds_its_agent_in_any_room_and_is_not_sent() {
    let (a, _b, claude) = rooms().await;
    claude.set("choice", &choice("[3,1]", true));
    let secret = "the search page is slow";
    let routed = routed(&a, secret).await;
    assert!(routed.sure && routed.failure.is_none());

    // The numbers are those of the question.
    let asked: serde_json::Value = serde_json::from_str(&claude.read("asked")).unwrap();
    assert_eq!(asked["message"], secret);
    assert_eq!(asked["files"][0], "plan.pdf");
    let places = asked["places"].as_array().unwrap();
    assert_eq!(places.len(), 3);
    let name = |at: usize| {
        let place = &places[at];
        let word = |key: &str| place[key].as_str().unwrap().to_owned();
        format!("{} {}", word("room"), word("agent"))
    };
    assert_eq!(named(&routed), [name(2), name(0)]);
    // Those that lead come first.
    assert_eq!(places[2]["agent"], "three@beta");

    // Others can read the arguments of a program.
    let calls = claude.read("log");
    assert!(calls.contains("--tools") && calls.contains("--safe-mode"));
    assert!(!calls.contains(secret), "{calls}");

    // Only a client sends it, in that room.
    let history = Request::History {
        before: None,
        limit: 50,
        with: None,
    };
    let sent = items(a.ask(history).await.unwrap());
    let is_message = |item: &Item| matches!(item.event, Event::Message(_));
    assert!(!sent.iter().any(is_message));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_chooses_if_it_is_unclear_or_they_want_to() {
    let (a, _b, claude) = rooms().await;
    claude.set("choice", &choice("[1,2]", false));
    let unsure = routed(&a, "fix the login").await;
    assert_eq!((unsure.places.len(), unsure.sure), (2, false));

    // Nothing fits: all are offered.
    claude.set("choice", &choice("[]", true));
    let none = routed(&a, "stop").await;
    assert_eq!((none.places.len(), none.sure), (3, false));

    claude.set("choice", &choice("[1]", true));
    let set = |always_ask| Request::Route(RouteAsk::Set { always_ask });
    a.ask(set(true)).await.unwrap();
    assert!(!routed(&a, "fix the login").await.sure);
    let shown = a.ask(Request::Route(RouteAsk::Show)).await.unwrap();
    let router = RouterInfo::default();
    let expected = Reply::Router {
        always_ask: true,
        tune: Default::default(),
        router,
    };
    assert_eq!(shown, expected);
    a.ask(set(false)).await.unwrap();
    assert!(routed(&a, "fix the login").await.sure);

    // An agent must not choose that messages go out unseen.
    a.set_pin(None, Some(PIN)).await;
    assert_eq!(a.code(set(false)).await, "control.locked");
}

#[tokio::test(flavor = "multi_thread")]
async fn without_an_answer_of_claude_the_human_still_can_choose() {
    let (a, _b, claude) = rooms().await;
    for wrong in ["no form", &choice("[9]", true)] {
        claude.set("choice", wrong);
        let routed = routed(&a, "fix the login").await;
        assert_eq!((routed.places.len(), routed.sure), (3, false));
        assert_eq!(routed.failure.unwrap().code, "route.failed");
    }
    claude.set("broken", "");
    let failure = routed(&a, "fix the login").await.failure.unwrap();
    assert!(failure.message.contains("no space left"), "{failure:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn claude_is_not_asked_if_there_is_no_choice() {
    let mut a = Machine::start(&Addresses::default()).await;
    a.create("alpha").await;
    let claude = Claude::install(&mut a, quick()).await;
    assert_eq!(a.code(find("hello")).await, "route.nobody");
    a.enable("s-one", "one").await;
    let empty = RouteAsk::Find {
        text: " ".into(),
        files: Vec::new(),
    };
    assert_eq!(a.code(Request::Route(empty)).await, "route.empty");
    let only = routed(&a, "hello").await;
    assert_eq!(
        (named(&only), only.sure),
        (vec!["home one@alpha".into()], true)
    );

    // One that blocks messages gets none.
    let block = Request::SetPolicy {
        scope: Scope::Agent("one@alpha".parse().unwrap()),
        policy: Some(Policy::Block),
    };
    a.ask(block).await.unwrap();
    assert_eq!(a.code(find("hello")).await, "route.nobody");
    assert!(claude.calls("-p").is_empty());
}

/// What was said before tells who a short message goes on with.
#[tokio::test(flavor = "multi_thread")]
async fn the_last_messages_of_the_human_are_part_of_the_question() {
    let (a, _b, claude) = rooms().await;
    claude.set("choice", &choice("[1]", true));
    let send = Request::Send {
        from: Sender::User,
        to: "two@alpha".parse().unwrap(),
        text: "make it green".into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    };
    with(&a, "own").await.request(&send).await.unwrap();
    routed(&a, "and larger").await;
    let asked: serde_json::Value = serde_json::from_str(&claude.read("asked")).unwrap();
    let recent = &asked["recent"][0];
    assert_eq!(
        (&recent["room"], &recent["to"], &recent["text"]),
        (&"own".into(), &"two@alpha".into(), &"make it green".into())
    );
}
