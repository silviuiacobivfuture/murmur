//! What waits in all sessions, and what was read on any machine.

use std::time::Duration;

use murmur_client::Client;
use murmur_proto::{
    Event, Greeting, InboxItem, Item, PeerMessage, Reply, Request, Secret, Sender, Status,
};
use tokio::time::timeout;

use crate::common::{
    Machine, PASSWORD, PATIENCE, all_online,
    inbox::{id, inbox, item, read_all, told, until},
    items, pair,
    raw::{Raw, hear, hello_as, say},
};
use crate::{
    humans::{office, send},
    sessions::with,
};

const PIN: &str = "4711";

async fn past(client: &mut Client) -> Vec<Item> {
    let history = Request::History {
        before: None,
        limit: 100,
        with: None,
    };
    items(client.request(&history).await.unwrap())
}

/// Whether a machine said that it has this version.
fn runs(version: &str) -> impl Fn(&Status) -> bool {
    move |status| {
        let mut facts = status.machines.iter().filter_map(|m| m.facts.as_ref());
        facts.any(|facts| facts.version == version)
    }
}

fn enable(claude: &str) -> Request {
    Request::EnableAgent {
        claude_session: claude.into(),
        name: None,
        title: Some(claude.into()),
        folder: "/work".into(),
        switch: false,
    }
}

fn agent(name: &str) -> Sender {
    Sender::Agent(name.parse().unwrap())
}

/// The agent takes what the Human wrote, and says something at the end.
async fn answers(machine: &Machine, claude: &str, text: &str) {
    let mut client = machine.client().await;
    takes(&mut client, claude).await;
    ends_turn(&mut client, claude, text).await;
}

/// The daemon learns just after the agent did that it has the message, and takes
/// nothing for an answer to it before. A Claude needs seconds to answer. A test
/// is faster, so what follows has to come through the same client, in order.
async fn takes(client: &mut Client, claude: &str) {
    let wait = Request::Wait {
        claude_session: claude.into(),
    };
    assert_eq!(items(client.request(&wait).await.unwrap()).len(), 1);
}

async fn ends_turn(client: &mut Client, claude: &str, text: &str) {
    for working in [true, false] {
        let turn = Request::Turn {
            claude_session: claude.into(),
            working,
            by_user: false,
            activity: None,
            title: None,
            answer: Some(text.into()),
        };
        client.request(&turn).await.unwrap();
    }
}

fn ask(claude: &str, text: &str) -> Request {
    Request::AskUser {
        claude_session: claude.into(),
        text: text.into(),
        why: String::new(),
        options: vec![],
    }
}

/// `alpha` is in `home` with agents `one` and `two`, and in `shop` with
/// `three` and `four`. Only `shop` has a PIN.
async fn two_sessions(a: &Machine) {
    a.create("alpha").await;
    let create = Request::CreateSession {
        session: "shop".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Secret(PASSWORD.into()),
        another: true,
    };
    a.ask(create).await.unwrap();
    for (session, agents) in [("home", ["one", "two"]), ("shop", ["three", "four"])] {
        let mut client = with(a, session).await;
        for agent in agents {
            client.request(&enable(agent)).await.unwrap();
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn one_list_shows_what_waits_in_every_session() {
    let a = Machine::start(&Default::default()).await;
    // Before there is a session, nothing waits.
    assert!(inbox(&a).await.is_empty());
    two_sessions(&a).await;
    assert!(inbox(&a).await.is_empty());
    let (mut home, mut shop) = (with(&a, "home").await, with(&a, "shop").await);
    let go = send(Sender::User, "one@alpha", "go");
    home.request(&go).await.unwrap();
    answers(&a, "one", "went").await;
    let please = send(agent("three"), "four@alpha", "please");
    shop.request(&please).await.unwrap();
    // Two sessions have no order within the same millisecond.
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    a.ask(ask("two", "which?")).await.unwrap();
    // What blocks an agent comes first, also if it is newer.
    let items = inbox(&a).await;
    let expected = [
        ("approval", "shop", "please"),
        ("question", "home", "which?"),
        ("answer", "home", "went"),
    ];
    assert_eq!(told(&items), expected);

    // The ID leads to the session, where the answer goes.
    let mut client = with(&a, &items[0].session).await;
    let allow = Request::Decide {
        message: id(&items[0]),
        allow: true,
        note: String::new(),
    };
    client.request(&allow).await.unwrap();
    assert_eq!(told(&inbox(&a).await), expected[1..]);
    // The number next to a session does not count answers.
    let sessions = a.status().await.sessions;
    let waiting = sessions.iter().map(|s| (s.name.as_str(), s.waiting));
    let mut waiting: Vec<_> = waiting.collect();
    waiting.sort_unstable();
    assert_eq!(waiting, [("home", 1), ("shop", 0)]);
}

/// The inbox shows what anybody here sees of a session with a PIN, and opens
/// none of what that PIN protects.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_of_another_session_still_protects_what_it_did() {
    let a = Machine::start(&Default::default()).await;
    two_sessions(&a).await;
    let mut shop = with(&a, "shop").await;
    let go = send(Sender::User, "three@alpha", "go");
    shop.request(&go).await.unwrap();
    answers(&a, "three", "went").await;
    let please = send(agent("three"), "four@alpha", "please");
    shop.request(&please).await.unwrap();
    a.ask(ask("four", "which?")).await.unwrap();
    let set = Request::SetPin {
        current: None,
        new: Some(Secret(PIN.into())),
        password: crate::common::password(),
    };
    shop.request(&set).await.unwrap();

    // Somebody who never gave a PIN sees the same with and without the inbox.
    let listed = inbox(&a).await;
    assert_eq!(listed.len(), 3);
    let mut stranger = with(&a, "shop").await;
    let Reply::Status(status) = stranger.request(&Request::Status).await.unwrap() else {
        panic!("no status")
    };
    let past = past(&mut stranger).await;
    let open = status.approvals.iter().chain(&status.questions);
    let open: Vec<_> = open.chain(&past).collect();
    for waiting in &listed {
        let (_, item) = item(waiting);
        assert!(open.contains(&item), "{item:?}");
    }
    // Being allowed in one session, or to look, allows nothing in the other.
    let mut client = with(&a, "home").await;
    client.request(&Request::Inbox).await.unwrap();
    let session = "shop".into();
    client.request(&Request::Select { session }).await.unwrap();
    let allow = Request::Decide {
        message: id(&listed[0]),
        allow: true,
        note: String::new(),
    };
    let mut reply = send(Sender::User, "four@alpha", "that one");
    if let Request::Send { reply_to, .. } = &mut reply {
        *reply_to = Some(id(&listed[1]));
    }
    for request in [allow, reply] {
        let refused = client.request(&request).await.unwrap_err();
        assert_eq!(refused.failure().code, "control.locked");
    }
    // Reading needs none, and so does having read.
    let answers = vec![id(&listed[2])];
    client
        .request(&Request::MarkRead { answers })
        .await
        .unwrap();
    assert_eq!(inbox(&a).await.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_was_read_on_one_machine_is_gone_on_the_other() {
    let (mut a, mut b) = pair().await;
    a.enable("sa", "one").await;
    let go = send(Sender::User, "one@alpha", "go");
    a.ask(go).await.unwrap();
    answers(&a, "sa", "0").await;
    let mut client = a.client().await;
    for n in 1..40 {
        ends_turn(&mut client, "sa", &n.to_string()).await;
    }
    let newest = |items: &[InboxItem]| told(items) == [("answer", "home", "39")];
    for machine in [&a, &b] {
        until(machine, "one answer", newest).await;
    }
    read_all(&b).await;
    assert!(inbox(&b).await.is_empty());
    until(&a, "read on alpha", <[_]>::is_empty).await;
    // Alpha keeps that, although beta is off when it starts again.
    b.stop().await;
    a.stop().await;
    a.resume().await;
    assert!(inbox(&a).await.is_empty());
    // Beta was off while alpha's Human read the next one.
    a.enable("sa", "one").await;
    a.ask(send(Sender::User, "one@alpha", "go")).await.unwrap();
    answers(&a, "sa", "next").await;
    read_all(&a).await;
    b.resume().await;
    b.until("both online", all_online(2)).await;
    let mut client = b.client().await;
    let is_next =
        |item: &Item| matches!(&item.event, Event::Answer(answer) if answer.text == "next");
    let arrived = async {
        while !past(&mut client).await.iter().any(is_next) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, arrived).await.unwrap();
    until(&b, "read on beta", <[_]>::is_empty).await;
    // Screens do not get these lists.
    let status = b.status().await;
    let facts = status.machines.iter().filter_map(|m| m.facts.as_ref());
    assert!(facts.map(|facts| facts.read.len()).eq([0, 0]));
}

/// Whoever looks at one session learns that an answer waits in another one, and
/// that it was read. The number of a session does not tell that.
#[tokio::test(flavor = "multi_thread")]
async fn answers_elsewhere_are_told() {
    let a = Machine::start(&Default::default()).await;
    two_sessions(&a).await;
    let mut shop = with(&a, "shop").await;
    let go = send(Sender::User, "three@alpha", "go");
    shop.request(&go).await.unwrap();
    let mut updates = with(&a, "home").await;
    let limit = Duration::from_secs(5);
    let mut three = a.client().await;
    takes(&mut three, "three").await;
    // Lets everything before this settle.
    tokio::time::sleep(Duration::from_millis(200)).await;
    updates.request(&Request::Subscribe).await.unwrap();
    ends_turn(&mut three, "three", "went").await;
    timeout(limit, updates.next()).await.unwrap().unwrap();
    while timeout(Duration::from_millis(300), updates.next())
        .await
        .is_ok()
    {}
    let answers = vec![id(&inbox(&a).await[0])];
    let read = Request::MarkRead { answers };
    shop.request(&read).await.unwrap();
    timeout(limit, updates.next()).await.unwrap().unwrap();
}

/// A machine with 0.2.1 says nothing about what was read, which harms nobody.
/// One of another Human may say what it wants.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_humans_own_machines_say_what_was_read() {
    let (a, b, mut c) = office().await;
    a.enable("sa", "one").await;
    a.ask(send(Sender::User, "one@alpha", "go")).await.unwrap();
    answers(&a, "sa", "went").await;
    let unread = |items: &[InboxItem]| told(items) == [("answer", "home", "went")];
    until(&b, "the answer", unread).await;
    assert!(inbox(&c).await.is_empty());
    let read = inbox(&a).await.iter().map(id).collect::<Vec<_>>();

    c.stop().await;
    a.until("gamma offline", |s| !all_online(3)(s)).await;
    let raw = Raw::instead_of(&c);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let (mut send, mut receive) = hello_as(&peer, Greeting::OWN).await;
    let facts = |version: &str| serde_json::json!({"version": version, "read": read}).to_string();
    let lie = PeerMessage::Facts(facts("9.9.9"));
    say(&mut send, &lie).await;
    a.until("the lie", runs("9.9.9")).await;
    assert!(unread(&inbox(&a).await));

    // Alpha does not tell Bo's machine what was read either.
    read_all(&a).await;
    let listen = async {
        loop {
            let message: PeerMessage = hear(&mut receive).await.unwrap();
            if let PeerMessage::Facts(facts) = message {
                assert!(!facts.contains("sequence"), "{facts}");
            }
        }
    };
    let _ = timeout(Duration::from_millis(500), listen).await;
    until(&b, "read on beta", <[_]>::is_empty).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_says_nothing_about_reading_is_no_trouble() {
    let (a, mut b) = pair().await;
    a.enable("sa", "one").await;
    a.ask(send(Sender::User, "one@alpha", "go")).await.unwrap();
    answers(&a, "sa", "went").await;
    b.stop().await;
    a.until("beta offline", |s| !all_online(2)(s)).await;
    let raw = Raw::instead_of(&b);
    let address = a.addresses.lock().unwrap()[0];
    let peer = raw.connect(&a, address).await;
    let old = Greeting {
        oldest: 1,
        newest: 3,
    };
    let (mut send, _receive) = hello_as(&peer, old).await;
    let facts = r#"{"version":"0.2.1","subagents":{},"restartable":[]}"#;
    say(&mut send, &PeerMessage::Facts(facts.into())).await;
    a.until("the old version", runs("0.2.1")).await;
    assert_eq!(told(&inbox(&a).await), [("answer", "home", "went")]);
}

/// What another Human's agents want of this one's waits here, and only here.
#[tokio::test(flavor = "multi_thread")]
async fn items_of_guests_reach_the_human_who_decides() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    c.enable("sc", "three").await;
    c.until("one is known", |s| {
        let mut others = s.machines.iter().filter(|m| !m.is_this);
        others.any(|machine| !machine.agents.is_empty())
    })
    .await;
    let request = send(agent("three"), "one@alpha", "let me in");
    c.ask(request).await.unwrap();
    c.ask(ask("sc", "for bo")).await.unwrap();
    let approval = |items: &[InboxItem]| told(items) == [("approval", "home", "let me in")];
    until(&a, "the approval", approval).await;
    let waiting = inbox(&a).await;
    assert_eq!(item(&waiting[0]).1.other_human.as_deref(), Some("bo"));
    let own = |items: &[InboxItem]| told(items) == [("question", "home", "for bo")];
    until(&c, "bo's own question", own).await;
}
