//! Another Human in the room.

use std::time::Duration;

use murmur_proto::{Delivery, Event, LoginAsk, Reply, Request, Scope, Secret, Sender, Status};

use murmur_client::place::Place;

use crate::common::{GUESTS, Machine, PASSWORD, all_online, items, pair};

pub fn invite(human: Option<&str>, owner: Option<&str>, password: Option<&str>) -> Request {
    Request::Invite {
        human: human.map(|name| name.parse().unwrap()),
        owner: owner.map(|name| name.parse().unwrap()),
        password: password.map(|password| Secret(password.into())),
    }
}

pub async fn code(machine: &Machine, request: Request) -> Secret {
    match machine.ask(request).await.unwrap() {
        Reply::Invited { code, .. } => code,
        other => panic!("unexpected {other:?}"),
    }
}

pub fn accept(code: &Secret, machine: &str) -> Request {
    Request::AcceptInvitation {
        code: code.clone(),
        machine: machine.parse().unwrap(),
        another: true,
        own: false,
    }
}

/// The owner has `alpha` and `beta`, Bo has `gamma`.
pub async fn office() -> (Machine, Machine, Machine) {
    let (a, b) = pair().await;
    let c = Machine::start(&a.addresses).await;
    let code = code(&a, invite(Some("bo"), Some("ann"), Some(PASSWORD))).await;
    c.ask(accept(&code, "gamma")).await.unwrap();
    for machine in [&a, &b, &c] {
        machine.until("all online", all_online(3)).await;
    }
    (a, b, c)
}

async fn texts(machine: &Machine) -> Vec<String> {
    let history = Request::History {
        before: None,
        limit: 100,
        with: None,
    };
    let text = |event| match event {
        Event::ClipText(text) => Some(text),
        Event::Message(message) => Some(message.text),
        _ => None,
    };
    let all = items(machine.ask(history).await.unwrap()).into_iter();
    all.filter_map(|item| text(item.event)).collect()
}

async fn copy(machine: &Machine, text: &str) {
    let text = text.into();
    machine.ask(Request::CopyText { text }).await.unwrap();
}

async fn until_text(machine: &Machine, text: &str) {
    let arrived = async {
        while !texts(machine).await.iter().any(|known| known == text) {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    let limit = Duration::from_secs(20);
    tokio::time::timeout(limit, arrived).await.expect(text);
}

pub fn send(from: Sender, to: &str, text: &str) -> Request {
    Request::Send {
        from,
        to: to.parse().unwrap(),
        text: text.into(),
        files: vec![],
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: false,
    }
}

fn humans(status: &Status) -> Vec<(String, bool, Vec<String>)> {
    let human = |human: &murmur_proto::HumanInfo| {
        let name = human.name.as_ref().map(ToString::to_string);
        let machines = human.machines.iter().map(ToString::to_string);
        (name.unwrap_or_default(), human.is_you, machines.collect())
    };
    status.humans.iter().map(human).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invited_human_is_in_the_room_with_their_own_machine() {
    let (a, _b, c) = office().await;
    let machines = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    for (machine, is_ann) in [(&a, true), (&c, false)] {
        let status = machine.status().await;
        let expected = [
            ("ann".into(), is_ann, machines(&["alpha", "beta"])),
            ("bo".into(), !is_ann, machines(&["gamma"])),
        ];
        assert_eq!(humans(&status), expected);
        assert_eq!(status.rooms[0].is_own, is_ann);
        assert_eq!(status.rooms[0].owner.as_ref().unwrap().as_str(), "ann");
        for machine in &status.machines {
            let is_bos = machine.name.as_str() == "gamma";
            assert_eq!(machine.is_foreign, is_ann == is_bos);
        }
    }
}

/// Their agents work together, and each Human decides for their own.
#[tokio::test(flavor = "multi_thread")]
async fn each_human_approves_what_reaches_their_agents() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    c.enable("sc", "three").await;
    let knows = |name: &'static str| {
        move |status: &Status| {
            let mut agents = status.machines.iter().flat_map(|m| &m.agents);
            agents.any(|agent| agent.name.as_str() == name)
        }
    };
    a.until("three is known", knows("three")).await;
    let from = Sender::Agent("one".parse().unwrap());
    a.ask(send(from, "three@gamma", "please review"))
        .await
        .unwrap();
    let waiting = c
        .until("it asks", |status| status.approvals.len() == 1)
        .await;
    // The owner sees that it waits, but has no say in it.
    let message = waiting.approvals[0].id;
    let decide = |allow| Request::Decide {
        message,
        allow,
        note: String::new(),
    };
    assert!(a.status().await.approvals.is_empty());
    assert_eq!(a.code(decide(true)).await, "human.not_yours");
    c.ask(decide(true)).await.unwrap();
    assert_eq!(c.receive("sc").await.len(), 1);

    let policy = |machine: &str| Request::SetPolicy {
        scope: Scope::Machine(machine.parse().unwrap()),
        policy: Some(murmur_core::Policy::Auto),
    };
    assert_eq!(a.code(policy("gamma")).await, "human.not_yours");
    assert_eq!(c.code(policy("alpha")).await, "human.not_yours");
    // Bo may choose not to be asked. Then what the Human writes arrives too.
    *c.place.lock().unwrap() = Place::Agent;
    assert_eq!(c.code(policy("gamma")).await, "login.agent");
    *c.place.lock().unwrap() = Place::Terminal("tests".into());
    c.loosen(&[], &[policy("gamma")]).await;
    let Reply::Sent { messages } = a
        .ask(send(Sender::User, "three@gamma", "hi"))
        .await
        .unwrap()
    else {
        panic!("not sent");
    };
    assert_eq!(messages.len(), 1);
    until_text(&c, "hi").await;
    let history = Request::History {
        before: None,
        limit: 10,
        with: None,
    };
    let all = items(c.ask(history).await.unwrap());
    let sent = all.iter().find(|item| item.id == messages[0].id).unwrap();
    assert_eq!(sent.state, Some(Delivery::Ready));
    // The agent has to know that it is not its own Human who writes.
    assert_eq!(sent.other_human.as_deref(), Some("ann"));
}

#[tokio::test(flavor = "multi_thread")]
async fn what_is_copied_stays_with_its_human() {
    let (a, b, c) = office().await;
    copy(&a, "of ann").await;
    copy(&c, "of bo").await;
    until_text(&b, "of ann").await;
    // Something sent later arrives, so the rest would have too.
    b.enable("sb", "two").await;
    c.enable("sc", "three").await;
    a.until("three is known", |status| {
        let mut agents = status.machines.iter().flat_map(|m| &m.agents);
        agents.any(|agent| agent.name.as_str() == "three")
    })
    .await;
    a.ask(send(Sender::User, "three@gamma", "for bo"))
        .await
        .unwrap();
    until_text(&c, "for bo").await;
    assert_eq!(texts(&c).await, ["for bo", "of bo"]);
    assert!(!texts(&b).await.contains(&"of bo".into()));
    assert!(!texts(&a).await.contains(&"of bo".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn pins_and_the_password_are_not_shared() {
    let (a, b, c) = office().await;
    let pin = |new: &str, password: &str| Request::SetPin {
        current: None,
        new: Some(Secret(new.into())),
        password: Some(Secret(password.into())),
    };
    a.ask(pin("1111", PASSWORD)).await.unwrap();
    b.until("the owner's machines share it", |status| status.pin_set)
        .await;
    copy(&a, "later").await;
    assert!(!c.status().await.pin_set);
    c.ask(pin("2222", GUESTS)).await.unwrap();
    let unlock = Request::Unlock {
        pin: Secret("1111".into()),
    };
    b.ask(unlock).await.unwrap();

    // Nobody can join through Bo's machine with the password, right or wrong.
    let d = Machine::start(&a.addresses).await;
    let through = *a.addresses.lock().unwrap().get(2).unwrap();
    for password in [PASSWORD, "a wrong password"] {
        let refused = d.join_at(through, "delta", password).await.unwrap_err();
        assert_eq!(refused.failure().code, "room.not_offered");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invited_human_adds_their_own_machines_with_a_pin() {
    let (a, _b, c) = office().await;
    *c.place.lock().unwrap() = Place::Agent;
    assert_eq!(c.code(invite(None, None, None)).await, "login.agent");
    *c.place.lock().unwrap() = Place::Terminal("tests".into());
    assert_eq!(
        c.code(invite(Some("cy"), None, None)).await,
        "human.owner_only"
    );
    assert_eq!(a.code(invite(None, None, None)).await, "invite.own_machine");
    let mut client = c.client().await;
    let pin = Secret("2222".into());
    let set = Request::SetPin {
        current: None,
        new: Some(pin.clone()),
        password: Some(Secret(GUESTS.into())),
    };
    client.request(&set).await.unwrap();
    assert_eq!(c.code(invite(None, None, None)).await, "control.locked");
    client.request(&Request::Unlock { pin }).await.unwrap();
    let invited = client.request(&invite(None, None, None)).await.unwrap();
    let Reply::Invited { code, .. } = invited else {
        panic!("unexpected {invited:?}");
    };
    let d = Machine::start(&a.addresses).await;
    // Whoever gets such a code from somebody else has to be warned.
    let mut own = accept(&code, "delta");
    assert_eq!(d.code(own.clone()).await, "invite.joins_inviter");
    if let Request::AcceptInvitation { own, .. } = &mut own {
        *own = true;
    }
    d.ask(own).await.unwrap();
    for machine in [&a, &c, &d] {
        let status = machine.until("all online", all_online(4)).await;
        assert_eq!(humans(&status)[1].2, ["delta", "gamma"]);
    }
    d.until("it has the PIN", |status| status.pin_set).await;
    copy(&c, "between mine").await;
    until_text(&d, "between mine").await;
    assert!(!texts(&a).await.contains(&"between mine".into()));

    // Their password shows who sets a first PIN, which would open another machine.
    let set = |current: Option<&str>, new: Option<&str>| Request::SetPin {
        current: current.map(|text| Secret(text.into())),
        new: new.map(|text| Secret(text.into())),
        password: None,
    };
    c.ask(set(Some("2222"), None)).await.unwrap();
    d.until("no PIN", |status| !status.pin_set).await;
    let first = set(None, Some("3333"));
    assert_eq!(d.code(first.clone()).await, "pin.password_needed");
    let machine = "delta".parse().unwrap();
    let typed = Request::Login(LoginAsk::In {
        password: Secret(GUESTS.into()),
        once: false,
    });
    c.ask_once(&[&typed, &Request::RemoveMachine { machine }])
        .await
        .unwrap();
    c.set_pin(None, Some("3333")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_invitation_works_once_and_only_as_long_as_it_is_open() {
    let (a, _b) = pair().await;
    let cases = [
        (
            invite(Some("bo"), Some("ann"), None),
            "invite.password_needed",
        ),
        (
            invite(Some("bo"), Some("ann"), Some("wrong password")),
            "pair.rejected",
        ),
        (
            invite(Some("bo"), None, Some(PASSWORD)),
            "invite.name_needed",
        ),
        (
            invite(Some("ann"), Some("ann"), Some(PASSWORD)),
            "human.name_taken",
        ),
    ];
    for (request, expected) in cases {
        let shown = format!("{request:?}");
        assert_eq!(a.code(request).await, expected, "{shown}");
    }
    let c = Machine::start(&a.addresses).await;
    let cancelled = code(&a, invite(Some("bo"), Some("ann"), Some(PASSWORD))).await;
    assert_eq!(a.status().await.invitations.len(), 1);
    let human = Some("bo".parse().unwrap());
    let cancel = Request::CancelInvitation { human };
    a.ask(cancel.clone()).await.unwrap();
    assert_eq!(a.code(cancel).await, "invite.gone");
    assert_eq!(c.code(accept(&cancelled, "gamma")).await, "invite.gone");

    let good = code(&a, invite(Some("bo"), None, Some(PASSWORD))).await;
    let cut = Secret(good.0[..good.0.len() - 1].into());
    assert_eq!(c.code(accept(&cut, "gamma")).await, "invite.invalid");
    c.ask(accept(&good, "gamma")).await.unwrap();
    assert!(a.status().await.invitations.is_empty());
    let d = Machine::start(&a.addresses).await;
    assert_eq!(d.code(accept(&good, "delta")).await, "invite.gone");
    assert_eq!(d.status().await.room, None);
}

/// Bo keeps a room of their own next to it, and nothing else of Ann's.
#[tokio::test(flavor = "multi_thread")]
async fn a_removed_human_is_out_with_all_their_machines() {
    let (a, b, c) = office().await;
    let own = Request::CreateRoom {
        room: "mine".parse().unwrap(),
        machine: "desk".parse().unwrap(),
        password: Some(Secret(GUESTS.into())),
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    c.ask(own).await.unwrap();
    assert_eq!(c.status().await.rooms.len(), 2);
    let remove = |human: &str| Request::RemoveHuman {
        human: human.parse().unwrap(),
    };
    let typed = Request::Login(LoginAsk::In {
        password: Secret(GUESTS.into()),
        once: false,
    });
    let refused = c.ask_once(&[&typed, &remove("bo")]).await.unwrap_err();
    assert_eq!(refused.failure().code, "human.owner_only");
    a.ask(remove("bo")).await.unwrap();
    for machine in [&a, &b] {
        machine.until("only Ann's", all_online(2)).await;
    }
    c.until("it is told", |status| {
        status
            .problems
            .iter()
            .any(|problem| problem.code == "room.removed")
    })
    .await;
    let mine = Request::Select {
        room: "mine".into(),
    };
    let mut client = c.client().await;
    client.request(&mine).await.unwrap();
    let Reply::Status(status) = client.request(&Request::Status).await.unwrap() else {
        panic!("no status");
    };
    assert!(status.problems.is_empty());
}
