//! One machine in several sessions at once.

use std::path::{Path, PathBuf};

use murmur_client::Client;
use murmur_proto::{Event, Reply, Request, Secret, Sender, Status};

use crate::common::{Machine, PASSWORD, all_online, items, pair, raw::Raw};

const OTHER: &str = "staple battery horse";

fn create(name: &str, another: bool) -> Request {
    Request::CreateSession {
        session: name.parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Secret(OTHER.into()),
        another,
    }
}

/// A client that stays with one session.
pub async fn with(machine: &Machine, session: &str) -> Client {
    let mut client = machine.client().await;
    let session = session.into();
    client.request(&Request::Select { session }).await.unwrap();
    client
}

async fn status(client: &mut Client) -> Status {
    match client.request(&Request::Status).await.unwrap() {
        Reply::Status(status) => status,
        other => panic!("unexpected {other:?}"),
    }
}

async fn texts(client: &mut Client) -> Vec<String> {
    let history = Request::History {
        before: None,
        limit: 100,
        with: None,
    };
    let items = items(client.request(&history).await.unwrap());
    let text = |event| match event {
        Event::ClipText(text) => Some(text),
        Event::Message(message) => Some(message.text),
        _ => None,
    };
    items.into_iter().filter_map(|i| text(i.event)).collect()
}

fn names(status: &Status) -> Vec<&str> {
    status.sessions.iter().map(|s| s.name.as_str()).collect()
}

fn enable(claude: &str, switch: bool) -> Request {
    Request::EnableAgent {
        claude_session: claude.into(),
        name: None,
        title: Some("worker".into()),
        folder: "/work".into(),
        switch,
    }
}

/// To the worker on a machine, with its name as the text.
fn send(machine: &str) -> Request {
    Request::Send {
        from: Sender::User,
        to: format!("worker@{machine}").parse().unwrap(),
        text: machine.into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

/// `alpha` is in `home` with `beta`, and in `office` with `gamma`.
async fn two() -> (Machine, Machine, Machine) {
    let (a, b) = pair().await;
    a.ask(create("office", true)).await.unwrap();
    let c = Machine::start(&a.addresses).await;
    let Reply::Sessions { sessions, .. } = c.ask(Request::FindSessions).await.unwrap() else {
        panic!("no sessions");
    };
    let mut found: Vec<_> = sessions.iter().map(|s| s.name.as_str()).collect();
    found.dedup();
    assert_eq!(found, ["home", "office"]);
    let office = sessions.iter().find(|s| s.name.as_str() == "office");
    let office = office.unwrap();
    c.ask(Request::Join {
        through: office.address,
        machine: "gamma".parse().unwrap(),
        password: Secret(OTHER.into()),
        session: Some(office.id),
        another: false,
    })
    .await
    .unwrap();
    c.until("both online", all_online(2)).await;
    (a, b, c)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_is_in_two_sessions_that_share_nothing() {
    let (mut a, b, c) = two().await;
    for machine in [&b, &c] {
        machine.enable("s", "worker").await;
    }
    for (session, other) in [("home", "beta"), ("office", "gamma")] {
        let client = &mut with(&a, session).await;
        while status(client)
            .await
            .machines
            .iter()
            .all(|m| m.agents.is_empty())
        {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let status = status(client).await;
        assert_eq!(names(&status), ["home", "office"]);
        assert!(status.machines.iter().any(|m| m.name.as_str() == other));
        assert_eq!(status.machines.len(), 2);
        let shown = status.sessions.iter().find(|s| s.is_shown).unwrap();
        assert_eq!(Some(&shown.name), status.session.as_ref());
        assert_eq!((shown.machines, shown.online), (2, 2));
        client.request(&send(other)).await.unwrap();
    }
    for (machine, own) in [(&b, "beta"), (&c, "gamma")] {
        let mut client = machine.client().await;
        while texts(&mut client).await.is_empty() {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(texts(&mut client).await, [own]);
        assert_eq!(names(&machine.status().await).len(), 1);
    }

    // Both are there again after a restart, with their connections.
    a.stop().await;
    a.resume().await;
    for (session, other) in [("home", "beta"), ("office", "gamma")] {
        let mut client = with(&a, session).await;
        while !all_online(2)(&status(&mut client).await) {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(texts(&mut client).await, [other]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_session_has_to_be_asked_for_by_a_new_name() {
    let (a, b) = pair().await;
    assert_eq!(
        a.code(create("office", false)).await,
        "session.already_joined"
    );
    assert_eq!(a.code(create("home", true)).await, "session.name_taken");
    let weak = Request::CreateSession {
        session: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Secret("short".into()),
        another: true,
    };
    assert_eq!(a.code(weak).await, "pair.password_too_short");
    // Nothing is left of it.
    assert_eq!(names(&a.status().await), ["home"]);
    let folder = a.folder.path().join("data/sessions");
    assert_eq!(std::fs::read_dir(folder).unwrap().count(), 0);
    // Joining the same one twice makes no sense.
    let through = a.addresses.lock().unwrap()[0];
    let again = Request::Join {
        through,
        machine: "beta-2".parse().unwrap(),
        password: Secret(PASSWORD.into()),
        session: None,
        another: true,
    };
    assert_eq!(b.code(again).await, "session.already_joined");
    let unknown = Request::Select {
        session: "nowhere".into(),
    };
    assert_eq!(a.code(unknown).await, "session.unknown");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_in_one_session_until_the_human_moves_it() {
    let (a, _b, c) = two().await;
    let (mut home, mut office) = (with(&a, "home").await, with(&a, "office").await);
    home.request(&enable("s", false)).await.unwrap();
    let refused = office.request(&enable("s", false)).await.unwrap_err();
    assert_eq!(refused.failure().code, "agent.elsewhere");
    // Hooks do not know about sessions. They reach the right one anyway.
    let found = async |machine: &Machine| {
        let mut client = machine.client().await;
        let claude_session = "s".to_owned();
        client
            .request(&Request::FindAgent { claude_session })
            .await
            .unwrap();
        status(&mut client).await.session.unwrap().to_string()
    };
    assert_eq!(found(&a).await, "home");
    office.request(&enable("s", true)).await.unwrap();
    assert_eq!(found(&a).await, "office");
    let agents = |status: &Status| {
        let shown = status.sessions.iter();
        shown.map(|s| s.agents.len()).collect::<Vec<_>>()
    };
    assert_eq!(agents(&a.status().await), [0, 1]);

    // A message from the other session's machine arrives without more ado.
    let send = Request::Send {
        from: Sender::User,
        to: "worker@alpha".parse().unwrap(),
        text: "hello".into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    };
    c.until("the agent is known", |status| {
        status.machines.iter().any(|m| !m.agents.is_empty())
    })
    .await;
    c.ask(send).await.unwrap();
    let mut waiting = a.client().await;
    let wait = Request::Wait {
        claude_session: "s".into(),
    };
    let received = items(waiting.request(&wait).await.unwrap());
    assert_eq!(received.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn leaving_one_session_leaves_the_other_alone() {
    // Whether it is the first one or not.
    for (leave, stay) in [("office", "home"), ("home", "office")] {
        let (mut a, _b, _c) = two().await;
        with(&a, leave)
            .await
            .request(&Request::Leave)
            .await
            .unwrap();
        a.until("one is left", |status| names(status) == [stay])
            .await;
        // Whoever names no session is with the one that is left.
        a.until("both online", all_online(2)).await;
        a.stop().await;
        a.resume().await;
        a.until("both online", all_online(2)).await;
        assert_eq!(names(&a.status().await), [stay]);
        // There is room for another one.
        a.ask(create("third", true)).await.unwrap();
        assert_eq!(a.status().await.sessions.len(), 2);
    }
}

/// How many sessions the next start would find.
fn kept(folder: &Path) -> usize {
    let further = std::fs::read_dir(folder.join("sessions")).unwrap();
    let mut folders: Vec<_> = further.map(|entry| entry.unwrap().path()).collect();
    folders.push(folder.to_owned());
    let has_session = |folder: &&PathBuf| folder.join("session.json").exists();
    folders.iter().filter(has_session).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_that_was_left_stays_gone_if_murmur_stops_right_after() {
    for (leave, stay) in [("office", "home"), ("home", "office")] {
        let (mut a, _b, _c) = two().await;
        let mut client = with(&a, leave).await;
        client.request(&Request::Leave).await.unwrap();
        // It could end at this very moment, and must not come back then.
        assert_eq!(kept(&a.folder.path().join("data")), 1);
        a.stop().await;
        a.resume().await;
        assert_eq!(names(&a.status().await), [stay]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_without_a_pin_is_no_way_around_the_page() {
    let (a, _b, _c) = two().await;
    let new = Some(Secret("4321".into()));
    let pin = Request::SetPin {
        current: None,
        new,
        password: crate::common::password(),
    };
    with(&a, "home").await.request(&pin).await.unwrap();
    let mut office = with(&a, "office").await;
    for request in [Request::SetWeb { enabled: true }, Request::PairPhone] {
        let refused = office.request(&request).await.unwrap_err();
        assert_eq!(refused.failure().code, "web.elsewhere");
    }
    // Unlocking one session does not unlock the other.
    let mut client = with(&a, "home").await;
    let unlock = Request::Unlock {
        pin: Secret("4321".into()),
    };
    client.request(&unlock).await.unwrap();
    client
        .request(&Request::SetWeb { enabled: true })
        .await
        .unwrap();
    for session in ["office", "home"] {
        let session = session.into();
        client.request(&Request::Select { session }).await.unwrap();
    }
    let refused = client.request(&Request::PairPhone).await.unwrap_err();
    assert_eq!(refused.failure().code, "control.locked");
}

/// Whoever looks at one session learns what waits in the others.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_in_one_session_is_told_in_the_other() {
    let (a, _b, _c) = two().await;
    let mut updates = with(&a, "office").await;
    updates.request(&Request::Subscribe).await.unwrap();
    let mut home = with(&a, "home").await;
    home.request(&enable("sa", false)).await.unwrap();
    let told = async {
        loop {
            updates.next().await.unwrap();
            let shown = status(&mut with(&a, "office").await).await;
            let home = shown.sessions.iter().find(|s| !s.is_shown).unwrap();
            if home.agents.len() == 1 {
                return;
            }
        }
    };
    let limit = std::time::Duration::from_secs(5);
    tokio::time::timeout(limit, told).await.expect("not told");
}

/// Versions that know only one session name none.
#[tokio::test(flavor = "multi_thread")]
async fn an_older_version_reaches_the_first_session() {
    let (a, _b, _c) = two().await;
    let address = a.addresses.lock().unwrap()[0];
    let raw = Raw::stranger(9);
    let peer = raw.endpoint.connect_to_pair(address, None).await.unwrap();
    assert_eq!(peer.id, Raw::id_of(&a));
}
