//! The router: an agent in no room that hands messages of the Human on. Who it is, and who
//! follows, is the same code as for a lead, see `always_lead`.

use std::time::Duration;

use murmur_client::{Lines, connect};
use murmur_daemon::Timing;
use murmur_proto::*;
use tokio::time::sleep;

use super::{drive::Plugin, own::together};
use crate::common::{
    claude::*,
    inbox::{inbox, item, until},
    *,
};

const SESSION: &str = NEW;

fn soon() -> Timing {
    Timing {
        lead_takes: Duration::from_millis(1_500),
        lead_settles: Duration::from_millis(300),
        ..quick()
    }
}

pub(super) fn route(ask: RouteAsk) -> Request {
    Request::Route(ask)
}

fn find(text: &str) -> Request {
    route(RouteAsk::Find {
        text: text.into(),
        files: Vec::new(),
    })
}

pub(super) async fn say(machine: &Machine, text: &str) -> EntryId {
    let say = route(RouteAsk::Say {
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
    });
    // As each message of the Human in a room with a PIN.
    match human(machine, say).await.unwrap() {
        Reply::Sent { messages } => messages[0].id,
        other => panic!("unexpected {other:?}"),
    }
}

pub(super) async fn targets(machine: &Machine, session: Option<&str>) -> Vec<RouteTarget> {
    let places = RouteAsk::Places {
        claude_session: session.map(Into::into),
    };
    match machine.ask(route(places)).await.unwrap() {
        Reply::RouteTargets { targets } => targets,
        other => panic!("unexpected {other:?}"),
    }
}

pub(super) fn hand_on(message: EntryId, target: &RouteTarget, session: &str) -> Request {
    route(RouteAsk::HandOn {
        claude_session: session.into(),
        message,
        room: target.room.clone(),
        to: target.to.clone(),
        note: "It works on the search.".into(),
    })
}

pub(super) async fn turn_on(machine: &Machine, on: bool) -> RouterInfo {
    // It can start a Claude, so it wants the PIN.
    let turn = route(RouteAsk::Turn { on });
    match human(machine, turn).await.unwrap() {
        Reply::Router { router, .. } => router,
        other => panic!("unexpected {other:?}"),
    }
}

async fn chat(machine: &Machine) -> Vec<Item> {
    let chat = RouteAsk::Chat {
        before: None,
        limit: 50,
    };
    items(machine.ask(route(chat)).await.unwrap())
}

/// `one` on alpha and `two` on beta, in one room and one group. Beta may start Claudes.
pub(super) async fn group() -> (Machine, Machine, Claude) {
    let (mut a, mut b) = pair().await;
    let claude = Claude::install(&mut b, soon()).await;
    a.stop().await;
    a.timing = soon();
    a.resume().await;
    together(&[&a, &b]).await;
    a.enable("sa", "one").await;
    b.until("the lead", |s| s.lead.is_some()).await;
    b.enable("sb", "two").await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |s| s.pin_set).await;
    human(&b, Request::AllowStart { allowed: true })
        .await
        .unwrap();
    (a, b, claude)
}

/// As `group`, with a router on beta.
pub(super) async fn routed() -> (Machine, Machine, Claude) {
    let (a, b, claude) = group().await;
    turn_on(&a, true).await;
    a.ask(find("the search is slow")).await.unwrap();
    let key = claude.key().await;
    claude.is_running(true);
    report(&b, SESSION, &key).await;
    for machine in [&a, &b] {
        machine.until("the router", |s| s.router.is_here()).await;
    }
    (a, b, claude)
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_starts_before_the_human_wants_it_and_writes() {
    let (a, b, claude) = group().await;
    a.ask(find("the search is slow")).await.unwrap();
    sleep(Duration::from_secs(2)).await;
    assert!(claude.calls("--bg").is_empty(), "it was never turned on");
    let info = turn_on(&a, true).await;
    assert_eq!(info.state, RouterState::Ready);
    sleep(Duration::from_secs(2)).await;
    assert!(claude.calls("--bg").is_empty(), "nobody wrote");

    a.ask(find("the search is slow")).await.unwrap();
    let key = claude.key().await;
    let call = claude.calls("--bg").remove(0);
    for word in ["--strict-mcp-config", "--tools", "mcp__murmur__hand_on"] {
        assert!(call.contains(word), "{call}");
    }
    claude.is_running(true);
    report(&b, SESSION, &key).await;
    let status = a.until("the router", |s| s.router.is_here()).await;
    assert_eq!(status.router.agent.unwrap().to_string(), "router@beta");
    // It is in no room, and leads none.
    let all = status.machines.iter().flat_map(|one| &one.agents);
    assert!(!all.into_iter().any(|one| one.name.as_str() == "router"));
    assert_eq!(status.lead.unwrap().to_string(), "one@alpha");
    sleep(Duration::from_secs(2)).await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_goes_on_word_for_word_with_the_note_beside_it() {
    let (a, b, _claude) = routed().await;
    let text = "The search is slow.\nLook at the index.";
    let message = say(&a, text).await;
    let got = loop {
        let got = b.receive(SESSION).await;
        if !got.is_empty() {
            break got;
        }
        sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(got[0].id, message);

    let all = targets(&b, Some(SESSION)).await;
    let target = all.iter().find(|one| one.to.to_string() == "one@alpha");
    let target = target.unwrap();
    let handed = b.ask(hand_on(message, target, SESSION)).await.unwrap();
    let Reply::Handed(HandedOn { handed, .. }) = handed else {
        panic!("unexpected {handed:?}");
    };
    let item = loop {
        if let Some(item) = a.receive("sa").await.pop() {
            break item;
        }
        sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(item.id, handed.entry);
    assert_eq!(item.through_router(), Some("It works on the search."));
    let Event::Message(said) = item.event else {
        panic!("no message");
    };
    assert_eq!((said.from, said.text.as_str()), (Sender::User, text));

    // Once, and everybody can see it.
    let again = b.ask(hand_on(message, target, SESSION)).await;
    assert_eq!(again.unwrap_err().failure().code, "route.handed");
    loop {
        let is_handed = |item: &Item| matches!(item.event, Event::Routed(_));
        if chat(&a).await.iter().any(is_handed) {
            break;
        }
        sleep(Duration::from_millis(20)).await;
    }

    // The Human prefers the other one. The first one has it already, and is named.
    let other = all.iter().find(|one| one.to.to_string() == "two@beta");
    let other = other.unwrap();
    let elsewhere = route(RouteAsk::Elsewhere {
        message,
        room: other.room.clone(),
        to: other.to.clone(),
    });
    let Reply::Handed(done) = human(&a, elsewhere).await.unwrap() else {
        panic!("not handed on");
    };
    assert!(done.handed.by_human && done.handed.note.is_empty());
    assert_eq!(done.kept_by.unwrap().to_string(), "one@alpha");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_model_counts_for_the_router_that_runs() {
    let (a, b, claude) = routed().await;
    let tune = |tune| route(RouteAsk::Tune { tune });
    let chosen = |tunes: Tunes| (tunes.agent.model, tunes.agent.effort);
    let haiku = Tune {
        model: Some("haiku".into()),
        effort: Some(Effort::Low),
    };
    // Before its plugin is there. It gets the choice when it connects.
    human(&b, tune(haiku.clone())).await.unwrap();
    let (mut plugin, first) = Plugin::listen(&b, SESSION).await;
    assert_eq!(chosen(first), (Some("haiku".into()), Some(Effort::Low)));
    // While it runs, and nothing starts again for it.
    let opus = Tune {
        model: Some("opus".into()),
        effort: None,
    };
    human(&b, tune(opus)).await.unwrap();
    let DriveOrder::Tune(next) = plugin.next().await else {
        panic!("no model");
    };
    assert_eq!(chosen(next), (Some("opus".into()), None));
    // Without a choice it uses what a router usually has.
    human(&b, tune(Tune::default())).await.unwrap();
    let DriveOrder::Tune(next) = plugin.next().await else {
        panic!("no model");
    };
    assert_eq!(chosen(next), (Some("sonnet".into()), None));
    // The choice belongs to a machine, and the router runs on another one.
    human(&a, tune(haiku)).await.unwrap();
    plugin.silence().await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn turned_off_it_ends_and_the_quick_way_stays() {
    let (a, b, claude) = routed().await;
    let info = turn_on(&a, false).await;
    assert_eq!(info, RouterInfo::default());
    b.until("no router", |s| !s.router.is_on()).await;
    claude.until_called("stop", 1).await;
    let say = route(RouteAsk::Say {
        text: "x".into(),
        files: Vec::new(),
        reply_to: None,
    });
    assert_eq!(human_code(&a, say).await, "route.away");
    let found = a.ask(find("the search is slow")).await.unwrap();
    assert!(matches!(found, Reply::Routed(_)));
    sleep(Duration::from_secs(2)).await;
    assert_eq!(claude.calls("--bg").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_closed_router_is_replaced_only_when_something_waits() {
    let (a, b, claude) = routed().await;
    b.ask(offline(SESSION)).await.unwrap();
    a.until("none", |s| !s.router.is_here()).await;
    sleep(Duration::from_secs(3)).await;
    assert_eq!(claude.calls("--bg").len(), 1, "nobody needs one now");
    a.ask(find("the login is broken")).await.unwrap();
    claude.until_called("--bg", 2).await;
}

/// What the inbox has of the router, with what it says.
async fn from_router(machine: &Machine) -> Vec<(EntryId, String)> {
    let all = inbox(machine).await.into_iter();
    let all = all.filter(InboxItem::is_of_router);
    let said = all.map(|entry| {
        let (_, item) = item(&entry);
        let Event::Answer(answer) = &item.event else {
            panic!("unexpected {item:?}");
        };
        (item.id, answer.text.clone())
    });
    said.collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_of_it_is_in_the_inbox_of_each_machine_until_it_is_read() {
    let (a, b, _claude) = routed().await;
    say(&a, "Fix it").await;
    let mut client = b.client().await;
    let wait = Request::Wait {
        claude_session: SESSION.into(),
    };
    client.request(&wait).await.unwrap();
    for working in [true, false] {
        let mut ended = turn(SESSION, working);
        if let Request::Turn { answer, .. } = &mut ended {
            *answer = Some("The shop or the office?".into());
        }
        client.request(&ended).await.unwrap();
    }
    for machine in [&a, &b] {
        until(machine, "the question", |all| {
            all.iter().any(InboxItem::is_of_router)
        })
        .await;
    }
    let asked = from_router(&a).await;
    assert_eq!(asked[0].1, "The shop or the office?");
    // An older client could not show it, and would lose its whole inbox.
    let mut old = Lines::new(connect(&a.socket()).await.unwrap());
    let request = Asked {
        reads: 6,
        request: Request::Inbox,
    };
    old.write(&request).await.unwrap();
    let Reply::Inbox { items, .. } = old.read().await.unwrap().unwrap() else {
        panic!("no inbox");
    };
    assert!(!items.iter().any(InboxItem::is_of_router));

    let read = Request::MarkRead {
        answers: vec![asked[0].0],
    };
    a.ask(read).await.unwrap();
    assert!(from_router(&a).await.is_empty());
    until(&b, "read there too", |all| {
        !all.iter().any(InboxItem::is_of_router)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn what_took_the_quick_way_is_in_its_chat_and_nothing_else_is() {
    let (a, _b, _claude) = routed().await;
    let send = |text: &str| Request::Send {
        from: Sender::User,
        to: "one@alpha".parse().unwrap(),
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    };
    a.ask(find("Look at the index")).await.unwrap();
    for text in [
        "Look at the index",
        "Only for one@alpha",
        "Look at the index",
    ] {
        human(&a, send(text)).await.unwrap();
    }
    sleep(Duration::from_millis(300)).await;
    let all = chat(&a).await.into_iter();
    let quick = all.filter_map(|item| match item.event {
        Event::Routed(step) => match step.read() {
            Ok(RouterStep::Quick(quick)) => Some((quick.text, quick.to.to_string())),
            _ => None,
        },
        _ => None,
    });
    let quick: Vec<_> = quick.collect();
    let only = ("Look at the index".to_owned(), "one@alpha".to_owned());
    assert_eq!(quick, [only]);
}
