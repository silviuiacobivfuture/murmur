//! A room moves to another net with its machines: first what it does, then the yes, how far
//! it is, and the way back.

use std::time::Duration;

use murmur_core::Diagnostic;
use murmur_proto::*;

use super::{
    net_list::{list, state, until},
    nets::{active, change, name, request, two},
    own::{login, together},
};
use crate::common::{thief::Thief, *};

async fn preview(machine: &Machine, stay: &[&str]) -> MovePreview {
    let ask = LoginAsk::NetPreview {
        room: "home".into(),
        net: name("work"),
        stay: stay.iter().map(|one| name(one)).collect(),
    };
    match login(machine, ask).await {
        LoginReply::NetPreview(preview) => preview,
        other => panic!("unexpected {other:?}"),
    }
}

fn go(preview: &MovePreview, stay: &[&str]) -> Request {
    request(NetChange::MoveRoom {
        room: preview.id.clone(),
        net: preview.to.clone(),
        stay: stay.iter().map(|one| name(one)).collect(),
        mark: preview.mark.clone(),
    })
}

fn fate(preview: &MovePreview, machine: &str) -> MoveFate {
    let mut machines = preview.machines.iter();
    let found = machines.find(|one| one.name.as_str() == machine);
    found.unwrap().fate
}

/// Alpha knows that beta is signed in to both nets.
async fn ready() -> (Machine, Machine) {
    let (a, b) = two().await;
    together(&[&a, &b]).await;
    until(&[&a, &b], "both signed in", |list| {
        state(list, "work", "beta") == Some(NetCondition::SignedIn)
    })
    .await;
    (a, b)
}

/// The daemon opens everything again in between, so a question can be lost.
async fn until_over(machine: &Machine) -> RoomMove {
    for _ in 0..600 {
        let asked = machine.ask(Request::Login(LoginAsk::Nets)).await;
        if let Ok(Reply::Login(LoginReply::Nets(list))) = asked
            && let Some(moving) = list.moving.filter(|moving| moving.is_over)
        {
            return moving;
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
    panic!("it never ended: {:#?}", list(machine).await.moving);
}

fn state_of<'a>(moving: &'a RoomMove, machine: &str) -> &'a MoveState {
    let mut machines = moving.machines.iter();
    let found = machines.find(|one| one.name.as_str() == machine);
    &found.unwrap().state
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_moves_with_its_machines_and_comes_back() {
    let (a, b) = ready().await;
    b.enable("c1", "api").await;
    a.until("the agent", |status| {
        status.machines.iter().any(|one| !one.agents.is_empty())
    })
    .await;
    let plan = preview(&a, &[]).await;
    assert_eq!(
        (fate(&plan, "alpha"), fate(&plan, "beta")),
        (MoveFate::Moves, MoveFate::Moves)
    );
    assert_eq!(plan.blocked, None);
    let beta = plan.machines.iter().find(|one| !one.is_this).unwrap();
    assert_eq!(beta.agents, [name("api")]);
    // Looking changes nothing.
    assert_eq!((active(&a), active(&b)), ("home".into(), "home".into()));
    assert_eq!(a.status().await.net, Some(name("home")));

    a.ask(go(&plan, &[])).await.unwrap();
    let over = until_over(&a).await;
    for machine in ["alpha", "beta"] {
        assert_eq!(state_of(&over, machine), &MoveState::There, "{machine}");
    }
    assert_eq!((active(&a), active(&b)), ("work".into(), "work".into()));
    for machine in [&a, &b] {
        let status = machine.until("both there", all_online(2)).await;
        assert_eq!(status.net, Some(name("work")));
    }
    // Nobody switches beta back after the time for a try.
    let file = b.folder.path().join("data/trial.json");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "null");

    assert_eq!(over.back, Some(name("home")));
    a.ask(request(NetChange::MoveBack)).await.unwrap();
    let back = until_over(&a).await;
    assert_eq!((back.to, back.back), (name("home"), None));
    for machine in [&a, &b] {
        machine.until("both there", all_online(2)).await;
        assert_eq!(active(machine), "home");
    }
    let twice = a.code(request(NetChange::MoveBack)).await;
    assert_eq!(twice, "net.nothing_to_take_back");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_is_only_for_what_was_shown() {
    let (a, mut b) = ready().await;
    let plan = preview(&a, &[]).await;
    let Request::ChangeNets { change, .. } = go(&plan, &[]) else {
        unreachable!()
    };
    let wrong = Request::ChangeNets {
        change,
        password: Secret("not the password".into()),
    };
    assert_eq!(a.code(wrong).await, "pair.rejected");
    // Another choice than the one that was shown.
    assert_eq!(a.code(go(&plan, &["beta"])).await, "net.preview_old");
    b.stop().await;
    a.until("beta is off", |status| {
        status.machines.iter().any(|one| !one.online)
    })
    .await;
    assert_eq!(a.code(go(&plan, &[])).await, "net.preview_old");
    assert_eq!(a.status().await.net, Some(name("home")), "nothing moved");
    let now = preview(&a, &[]).await;
    assert_eq!(fate(&now, "beta"), MoveFate::Off);
    assert!(now.warnings().iter().any(|line| line.contains("alone")));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_human_decides_about_machines_that_cannot_come() {
    let (a, b) = ready().await;
    std::fs::write(b.folder.path().join("without-work"), "").unwrap();
    until(&[&a, &b], "not signed in", |list| {
        state(list, "work", "beta") == Some(NetCondition::NotSignedIn)
    })
    .await;
    let plan = preview(&a, &[]).await;
    assert_eq!(fate(&plan, "beta"), MoveFate::NotSignedIn);
    assert_eq!(plan.blocked, None, "the Human may still do it");
    a.ask(go(&plan, &[])).await.unwrap();
    let over = until_over(&a).await;
    let left = MoveState::Left(MoveFate::NotSignedIn);
    assert_eq!(state_of(&over, "beta"), &left);
    assert_eq!((active(&a), active(&b)), ("work".into(), "home".into()));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_left_out_stays() {
    let (a, b) = ready().await;
    let plan = preview(&a, &["beta"]).await;
    assert_eq!(fate(&plan, "beta"), MoveFate::Stays);
    let own = preview(&a, &["alpha"]).await;
    assert_eq!(own.blocked.unwrap().code, "net.start_elsewhere");
    let unknown = LoginAsk::NetPreview {
        room: "home".into(),
        net: name("work"),
        stay: vec![name("nobody")],
    };
    assert_eq!(a.code(Request::Login(unknown)).await, "machine.unknown");
    a.ask(go(&plan, &["beta"])).await.unwrap();
    until_over(&a).await;
    assert_eq!((active(&a), active(&b)), ("work".into(), "home".into()));
}

/// The machine uses one net at a time, so its other rooms are out of reach.
#[tokio::test(flavor = "multi_thread")]
async fn the_preview_names_the_other_rooms_that_a_machine_loses() {
    let (a, b) = ready().await;
    let studio = Request::CreateRoom {
        room: name("studio"),
        machine: name("beta"),
        password: None,
        another: true,
        pin: FirstPin::None,
    };
    b.ask(studio).await.unwrap();
    for _ in 0..200 {
        list(&b).await;
        let plan = preview(&a, &[]).await;
        let beta = plan.machines.iter().find(|one| !one.is_this).unwrap();
        if beta.loses == [name("studio")] {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("it never says so");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_was_taken_off_the_net_is_not_switched() {
    let (a, b) = ready().await;
    let off = NetChange::Allow {
        net: name("work"),
        machine: name("beta"),
        allowed: false,
    };
    change(&a, off).await;
    assert_eq!(fate(&preview(&a, &[]).await, "beta"), MoveFate::TakenOff);
    assert_eq!(active(&b), "home");
}

/// Somebody has one machine of the Human, with all its keys, but not the password.
#[tokio::test(flavor = "multi_thread")]
async fn a_stolen_machine_switches_no_other_one() {
    let (mut a, mut b) = ready().await;
    a.stop().await;
    let room = raw::room(&a);
    (a.as_own, b.as_own) = (true, true);
    let thief = Thief::connects(&a, &b).await;
    let switch = PeerAsked::Own(PeerOwn::Net(PeerNet::Switch {
        net: NetId {
            server: "https://work.example".into(),
            tailnet: "work.example".into(),
        },
        name: name("work"),
        room,
    }));
    for typed in [None, Some((Knows::Password, "another password"))] {
        let answer = thief.ask(&switch, typed).await;
        assert!(matches!(answer, PeerAnswer::Unproven(_)), "{answer:?}");
    }
    let keep = PeerAsked::Own(PeerOwn::Net(PeerNet::Keep { id: "00".into() }));
    let answer = thief.ask(&keep, None).await;
    let code = murmur_daemon::ControlError::NoTrial.code();
    assert!(
        matches!(&answer, PeerAnswer::Failed(failure) if failure.code == code),
        "{answer:?}"
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(active(&b), "home");
    assert_eq!(b.status().await.net, Some(name("home")));
}

/// Then it does not open everything again, and confirms the others all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_is_there_already_brings_the_others() {
    let (a, b) = ready().await;
    change(&a, NetChange::Use { net: name("work") }).await;
    until(&[&a], "alpha is there", |list| {
        state(list, "work", "alpha") == Some(NetCondition::Active)
    })
    .await;
    let plan = preview(&a, &[]).await;
    assert_eq!(fate(&plan, "alpha"), MoveFate::IsThere);
    a.ask(go(&plan, &[])).await.unwrap();
    until_over(&a).await;
    assert_eq!((active(&a), active(&b)), ("work".into(), "work".into()));
    let file = b.folder.path().join("data/trial.json");
    assert_eq!(std::fs::read_to_string(file).unwrap(), "null", "it stays");
}
