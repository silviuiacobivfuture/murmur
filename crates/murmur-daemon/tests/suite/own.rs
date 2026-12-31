//! One password for all machines and rooms of a Human.

use std::time::Duration;

use murmur_core::Label;
use murmur_daemon::Timing;
use murmur_proto::*;

use crate::common::{thief::Thief, *};

const NEW: &str = "completely new words";

fn label(name: &str) -> Label {
    name.parse().unwrap()
}

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

pub(super) async fn login(machine: &Machine, ask: LoginAsk) -> LoginReply {
    match machine.ask(Request::Login(ask)).await.unwrap() {
        Reply::Login(reply) => reply,
        other => panic!("unexpected {other:?}"),
    }
}

async fn info(machine: &Machine) -> LoginInfo {
    machine.status().await.login.unwrap()
}

/// Until all of them know each other as machines of one Human.
async fn together(machines: &[&Machine]) {
    let count = machines.len();
    for machine in machines {
        let is_there = |status: &Status| {
            let own = &status.login.as_ref().unwrap().machines;
            own.len() == count && own.iter().all(|one| one.online)
        };
        machine.until("one group", is_there).await;
    }
}

async fn rooms(machine: &Machine) -> Vec<RoomThere> {
    match login(machine, LoginAsk::Rooms).await {
        LoginReply::Rooms { rooms } => rooms,
        other => panic!("unexpected {other:?}"),
    }
}

/// Until it knows this many rooms.
async fn rooms_of(machine: &Machine, count: usize) -> Vec<RoomThere> {
    for _ in 0..1000 {
        let found = rooms(machine).await;
        if found.len() == count {
            return found;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("never {count} rooms: {:#?}", rooms(machine).await);
}

async fn another_room(machine: &Machine, name: &str) {
    let request = Request::CreateRoom {
        room: label(name),
        machine: label("beta"),
        password: None,
        another: true,
        pin: FirstPin::None,
    };
    machine.ask(request).await.unwrap();
}

/// A new machine finds the Human and logs in.
async fn log_in(machine: &Machine, name: &str, password: &str) -> Result<Reply, String> {
    let LoginReply::Found { humans, .. } = login(machine, LoginAsk::Find).await else {
        panic!("nothing found");
    };
    assert_eq!(humans.len(), 1, "{humans:?}");
    let ask = LoginAsk::Join {
        through: humans[0].address,
        machine: label(name),
        password: secret(password),
        current: None,
    };
    let reply = machine.ask(Request::Login(ask)).await;
    reply.map_err(|error| error.failure().code)
}

fn change(current: Option<&str>, password: &str) -> Request {
    Request::ChangePassword {
        password: secret(password),
        current: current.map(secret),
    }
}

fn enter(rooms: &[RoomThere], password: &str) -> Request {
    Request::Login(LoginAsk::Enter {
        rooms: rooms.iter().map(|room| room.id).collect(),
        password: secret(password),
    })
}

/// Shows that somebody knows the password.
async fn accepts(machine: &Machine, password: &str) -> Result<(), String> {
    let ask = Request::Login(LoginAsk::Enter {
        rooms: Vec::new(),
        password: secret(password),
    });
    let done = machine.ask(ask).await;
    done.map(|_| ()).map_err(|error| error.failure().code)
}

/// A changed one needs a moment to arrive.
async fn until_accepts(machine: &Machine, password: &str) {
    let knows = async {
        while accepts(machine, password).await.is_err() {
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
    };
    tokio::time::timeout(PATIENCE, knows).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_machine_logs_in_once_and_gets_every_room() {
    let (a, b) = pair().await;
    together(&[&a, &b]).await;
    another_room(&b, "studio").await;
    let mut c = Machine::start(&a.addresses).await;
    assert_eq!(
        log_in(&c, "gamma", "a wrong password").await.unwrap_err(),
        "pair.rejected"
    );
    log_in(&c, "gamma", PASSWORD).await.unwrap();
    together(&[&a, &b, &c]).await;
    // Being one of the machines opens no room.
    let there = rooms_of(&c, 2).await;
    assert!(
        there.iter().all(|room| room.state == RoomState::Open),
        "{there:?}"
    );
    assert!(c.status().await.rooms.is_empty());
    let wrong = c.ask(enter(&there, "a wrong password")).await;
    assert_eq!(wrong.unwrap_err().failure().code, "pair.rejected");
    let Reply::Login(LoginReply::Rooms { rooms: now }) =
        c.ask(enter(&there, PASSWORD)).await.unwrap()
    else {
        panic!("no rooms");
    };
    assert!(
        now.iter().all(|room| room.state == RoomState::Here),
        "{now:?}"
    );
    let names: Vec<_> = c
        .status()
        .await
        .rooms
        .into_iter()
        .map(|room| room.name)
        .collect();
    assert!(names.contains(&label("home")) && names.contains(&label("studio")));
    a.until("gamma in home", all_online(3)).await;
    // The group is in no list of rooms, and a restart keeps all of it.
    c.stop().await;
    c.resume().await;
    together(&[&a, &b, &c]).await;
    assert_eq!(c.status().await.rooms.len(), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_reaches_a_machine_that_was_off() {
    let (a, mut b) = pair().await;
    together(&[&a, &b]).await;
    // From now on `beta` can tell who signed a change.
    accepts(&b, PASSWORD).await.unwrap();
    b.stop().await;
    assert_eq!(a.code(change(None, NEW)).await, "password.old_needed");
    assert_eq!(
        a.code(change(Some("a wrong password"), NEW)).await,
        "pair.rejected"
    );
    a.ask(change(Some(PASSWORD), NEW)).await.unwrap();
    a.ask(change(Some(NEW), "and once more other words"))
        .await
        .unwrap();
    b.resume().await;
    until_accepts(&b, "and once more other words").await;
    b.until("nothing to do", |status| {
        !status.login.as_ref().unwrap().is_behind
    })
    .await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(accepts(&b, PASSWORD).await.is_err());
}

#[tokio::test(flavor = "multi_thread")]
async fn passwords_that_everybody_tries_are_refused() {
    let (a, _b) = pair().await;
    for bad in [
        "password-2026",
        "home alpha",
        "1234567890",
        "home-home-home",
    ] {
        assert_eq!(
            a.code(change(Some(PASSWORD), bad)).await,
            "password.common",
            "{bad}"
        );
    }
    assert_eq!(
        a.code(change(Some(PASSWORD), "short")).await,
        "pair.password_too_short"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_room_whose_machines_are_off_is_entered_later() {
    let (a, mut b) = pair().await;
    together(&[&a, &b]).await;
    another_room(&b, "studio").await;
    rooms_of(&a, 2).await;
    // The one that lets in later has to know who signed the ticket.
    accepts(&b, PASSWORD).await.unwrap();
    b.stop().await;
    let c = Machine::start(&a.addresses).await;
    log_in(&c, "gamma", PASSWORD).await.unwrap();
    let there = rooms_of(&c, 2).await;
    let Reply::Login(LoginReply::Rooms { rooms: now }) =
        c.ask(enter(&there, PASSWORD)).await.unwrap()
    else {
        panic!("no rooms");
    };
    let state = |name: &str| {
        now.iter()
            .find(|room| room.name.as_str() == name)
            .unwrap()
            .state
            .clone()
    };
    assert_eq!(state("home"), RoomState::Here);
    assert!(
        matches!(state("studio"), RoomState::Waits { .. }),
        "{now:?}"
    );
    b.resume().await;
    c.until("both rooms", |status| status.rooms.len() == 2)
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lost_machine_leaves_every_room_at_once() {
    let (a, b) = pair().await;
    together(&[&a, &b]).await;
    another_room(&b, "studio").await;
    let c = Machine::start(&a.addresses).await;
    log_in(&c, "gamma", PASSWORD).await.unwrap();
    let there = rooms_of(&c, 2).await;
    c.ask(enter(&there, PASSWORD)).await.unwrap();
    // `alpha` is not in the second room, and `beta` removes it there.
    a.until("gamma in home", all_online(3)).await;
    for _ in 0..500 {
        let all = rooms(&a).await;
        if all
            .iter()
            .all(|room| room.machines.contains(&label("gamma")))
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let remove = |password: &str| {
        Request::Login(LoginAsk::Remove {
            machine: label("gamma"),
            password: secret(password),
        })
    };
    assert_eq!(a.code(remove("a wrong password")).await, "pair.rejected");
    a.ask(remove(PASSWORD)).await.unwrap();
    a.until("only two", |status| status.machines.len() == 2)
        .await;
    for room in ["home", "studio"] {
        let gone = async {
            loop {
                let mut client = b.client().await;
                client
                    .request(&Request::Select { room: room.into() })
                    .await
                    .unwrap();
                let Reply::Status(status) = client.request(&Request::Status).await.unwrap() else {
                    panic!("no status");
                };
                if !status
                    .machines
                    .iter()
                    .any(|one| one.name.as_str() == "gamma")
                {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        };
        tokio::time::timeout(PATIENCE, gone)
            .await
            .unwrap_or_else(|_| panic!("still in {room}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_password_waits_and_any_machine_stops_it() {
    let addresses = Addresses::default();
    let timing = Timing {
        forgotten: Duration::from_secs(6),
        ..Timing::default()
    };
    let a = Machine::start_timed(&addresses, timing).await;
    let b = Machine::start_timed(&addresses, timing).await;
    a.create("alpha").await;
    let LoginReply::Found { humans, .. } = login(&b, LoginAsk::Find).await else {
        panic!("nothing found");
    };
    b.join_at(humans[0].address, "beta", PASSWORD)
        .await
        .unwrap();
    together(&[&a, &b]).await;
    let forgot = |new: &str| LoginAsk::Forgot { new: secret(new) };
    login(&a, forgot(NEW)).await;
    let waits = |status: &Status| !status.login.as_ref().unwrap().forgotten.is_empty();
    let told = b.until("it is told", waits).await.login.unwrap();
    assert_eq!(told.forgotten[0].machine, label("alpha"));
    assert!(accepts(&a, NEW).await.is_err());
    login(&b, LoginAsk::Stop).await;
    a.until("it is over", |status| !waits(status)).await;
    tokio::time::sleep(Duration::from_secs(8)).await;
    assert!(accepts(&a, NEW).await.is_err());
    tokio::time::sleep(Duration::from_secs(5)).await;
    accepts(&a, PASSWORD).await.unwrap();
    // Nobody stops the next one.
    login(&a, forgot(NEW)).await;
    b.until("it is told", waits).await;
    for machine in [&a, &b] {
        machine
            .until("its time is over", |status| !waits(status))
            .await;
        accepts(machine, NEW).await.unwrap();
        assert!(!info(machine).await.is_behind);
    }
}

/// The password of the machines can be replaced by each of them, so also by a stolen one.
/// Nobody else believes it, for the login neither.
#[tokio::test(flavor = "multi_thread")]
async fn a_password_that_a_thief_chose_opens_nothing() {
    const THEIRS: &str = "words of the thief";
    let (mut a, mut b) = pair().await;
    together(&[&a, &b]).await;
    accepts(&b, PASSWORD).await.unwrap();
    (a.as_own, b.as_own) = (true, true);
    let mut thief = Thief::takes(&mut a, &b).await;
    thief.replaces_password(THEIRS).await;
    b.until("it is replaced", |status| {
        status.login.as_ref().unwrap().is_behind
    })
    .await;
    let log_in = |password: &str| {
        Request::Login(LoginAsk::In {
            password: secret(password),
            once: false,
        })
    };
    assert_eq!(b.code(log_in(THEIRS)).await, "proof.wrong_password");
    assert_eq!(
        b.code(change(Some(THEIRS), NEW)).await,
        "proof.wrong_password"
    );
    b.ask(log_in(PASSWORD)).await.unwrap();
    b.ask(change(Some(PASSWORD), NEW)).await.unwrap();
    accepts(&b, NEW).await.unwrap();
}

/// With 0.6.0 a machine could be in a room without anybody typing the password on it.
#[tokio::test(flavor = "multi_thread")]
async fn machines_where_nobody_typed_the_password_come_together() {
    let (mut a, mut b) = pair().await;
    together(&[&a, &b]).await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
        std::fs::remove_dir_all(raw::data(machine).join("own")).unwrap();
        raw::set(machine, "password_proven", &(0u64, None::<Vec<u8>>));
        machine.resume().await;
    }
    together(&[&a, &b]).await;
    for machine in [&a, &b] {
        assert!(!info(machine).await.is_behind);
        accepts(machine, PASSWORD).await.unwrap();
    }
    a.ask(change(Some(PASSWORD), NEW)).await.unwrap();
    until_accepts(&b, NEW).await;
    assert!(!info(&b).await.is_behind);
}
