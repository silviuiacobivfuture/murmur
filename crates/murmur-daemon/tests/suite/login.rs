//! Where the Human is logged in, and what each kind of request wants. That a place is
//! told apart with real processes is tested in `murmur/tests/login.rs`.

use std::time::Duration;

use murmur_client::{Client, place::Place};
use murmur_proto::*;

use crate::common::*;

const PIN: &str = "4711";

pub(super) fn secret(text: &str) -> Secret {
    Secret(text.into())
}

pub(super) fn terminal(name: &str) -> Place {
    Place::Terminal(name.into())
}

/// A connection from there. The daemon looks once for each one.
pub(super) async fn at(machine: &Machine, place: Place) -> Client {
    *machine.place.lock().unwrap() = place;
    let mut client = machine.client().await;
    is_in(&mut client).await;
    client
}

async fn state(client: &mut Client, ask: LoginAsk) -> Result<LoginInfo, String> {
    match client.request(&Request::Login(ask)).await {
        Ok(Reply::Login(LoginReply::State(info))) => Ok(info),
        Ok(other) => panic!("unexpected {other:?}"),
        Err(error) => Err(error.failure().code),
    }
}

pub(super) async fn is_in(client: &mut Client) -> bool {
    state(client, LoginAsk::Show).await.unwrap().logged_in
}

pub(super) async fn log_in(
    client: &mut Client,
    password: &str,
    once: bool,
) -> Result<LoginInfo, String> {
    let password = secret(password);
    state(client, LoginAsk::In { password, once }).await
}

pub(super) async fn code(client: &mut Client, request: &Request) -> String {
    match client.request(request).await {
        Ok(_) => "done".into(),
        Err(error) => error.failure().code,
    }
}

/// Needs a login, and nothing more.
pub(super) fn change() -> Request {
    Request::SetPopups {
        popups: murmur_core::Popups::Off,
    }
}

/// Needs the password each time.
pub(super) fn removal() -> Request {
    Request::RemoveMachine {
        machine: "nobody".parse().unwrap(),
    }
}

pub(super) async fn alone() -> Machine {
    let machine = Machine::start(&Addresses::default()).await;
    *machine.place.lock().unwrap() = terminal("setup");
    machine.create("home").await;
    machine
}

#[tokio::test(flavor = "multi_thread")]
async fn a_login_is_for_one_terminal_and_outlives_the_daemon_but_no_logout() {
    let mut a = alone().await;
    let mut one = at(&a, terminal("one")).await;
    assert_eq!(code(&mut one, &change()).await, "login.needed");
    assert!(log_in(&mut one, "a wrong password", false).await.is_err());
    assert_eq!(code(&mut one, &change()).await, "login.needed");
    log_in(&mut one, PASSWORD, false).await.unwrap();
    assert_eq!(code(&mut one, &change()).await, "done");
    // Each command is a connection of its own.
    assert!(is_in(&mut at(&a, terminal("one")).await).await);
    assert!(!is_in(&mut at(&a, terminal("two")).await).await);
    // Where nobody can tell the place, only the connection counts.
    let mut nowhere = at(&a, Place::Nowhere).await;
    log_in(&mut nowhere, PASSWORD, false).await.unwrap();
    assert_eq!(code(&mut nowhere, &change()).await, "done");
    assert!(!is_in(&mut at(&a, Place::Nowhere).await).await);

    a.stop().await;
    a.resume().await;
    let mut one = at(&a, terminal("one")).await;
    assert!(is_in(&mut one).await);
    log_in(&mut one, PASSWORD, false).await.unwrap();
    log_in(&mut at(&a, terminal("two")).await, PASSWORD, false)
        .await
        .unwrap();
    state(&mut one, LoginAsk::Out { everywhere: false })
        .await
        .unwrap();
    assert!(!is_in(&mut at(&a, terminal("one")).await).await);
    let mut two = at(&a, terminal("two")).await;
    assert!(is_in(&mut two).await);
    state(&mut one, LoginAsk::Out { everywhere: true })
        .await
        .unwrap();
    assert!(!is_in(&mut two).await);
    assert!(!is_in(&mut at(&a, terminal("setup")).await).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_is_never_logged_in_whatever_it_shows() {
    let a = alone().await;
    let mut one = at(&a, terminal("one")).await;
    log_in(&mut one, PASSWORD, false).await.unwrap();
    let Reply::Login(LoginReply::Key { key }) =
        one.request(&Request::Login(LoginAsk::Key)).await.unwrap()
    else {
        panic!("no key");
    };
    let mut agent = at(&a, Place::Agent).await;
    let info = state(&mut agent, LoginAsk::Show).await.unwrap();
    assert!(info.is_agent && !info.logged_in);
    for once in [false, true] {
        let refused = log_in(&mut agent, PASSWORD, once).await;
        assert_eq!(refused.unwrap_err(), "login.agent");
    }
    let _ = state(&mut agent, LoginAsk::Use { key }).await;
    assert!(!is_in(&mut agent).await);
    for request in [change(), removal(), Request::Login(LoginAsk::Key)] {
        assert_eq!(code(&mut agent, &request).await, "login.agent");
    }
    // What agents need goes on, and so does each no.
    let decide = Request::Defaults(DefaultsAsk::Show);
    assert_eq!(code(&mut agent, &decide).await, "done");
    // It cannot choose a password on a machine that has one.
    let new = Request::ChangePassword {
        password: secret("a password of an agent"),
        current: Some(secret(PASSWORD)),
    };
    assert_eq!(code(&mut agent, &new).await, "login.agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_password_is_typed_each_time_for_what_cannot_be_undone() {
    let a = alone().await;
    let mut one = at(&a, terminal("one")).await;
    assert_eq!(code(&mut one, &removal()).await, "login.needed");
    log_in(&mut one, PASSWORD, false).await.unwrap();
    // It was just typed, and counts for one.
    assert_eq!(code(&mut one, &removal()).await, "machine.unknown");
    assert_eq!(code(&mut one, &removal()).await, "login.password");
    // Another room is another matter, so it does not count there.
    let office = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: None,
        another: true,
        pin: murmur_proto::FirstPin::None,
    };
    a.ask(office).await.unwrap();
    log_in(&mut one, PASSWORD, false).await.unwrap();
    let room = "office".into();
    one.request(&Request::Select { room }).await.unwrap();
    assert_eq!(code(&mut one, &removal()).await, "login.password");
    // In a script it counts for the connection only, but for this too.
    let mut script = at(&a, terminal("two")).await;
    log_in(&mut script, PASSWORD, true).await.unwrap();
    assert_eq!(code(&mut script, &change()).await, "done");
    log_in(&mut script, PASSWORD, true).await.unwrap();
    assert_eq!(code(&mut script, &removal()).await, "machine.unknown");
    assert!(!is_in(&mut at(&a, terminal("two")).await).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_pin_is_a_second_question_and_logs_nobody_in() {
    let mut a = alone().await;
    a.pin_kept = Duration::from_secs(600);
    a.set_pin(None, Some(PIN)).await;
    a.stop().await;
    a.resume().await;
    let unlock = Request::Unlock { pin: secret(PIN) };
    let mut one = at(&a, terminal("one")).await;
    log_in(&mut one, PASSWORD, false).await.unwrap();
    assert_eq!(code(&mut one, &change()).await, "control.locked");
    one.request(&unlock).await.unwrap();
    assert_eq!(code(&mut one, &change()).await, "done");
    // Not again for a while in this terminal.
    let mut again = at(&a, terminal("one")).await;
    assert_eq!(code(&mut again, &change()).await, "done");
    // Somebody is logged in elsewhere, and that is not enough.
    let mut two = at(&a, terminal("two")).await;
    two.request(&unlock).await.unwrap();
    assert_eq!(code(&mut two, &change()).await, "login.needed");
    log_in(&mut two, PASSWORD, false).await.unwrap();
    assert_eq!(code(&mut two, &change()).await, "done");
    // Not for an agent, which could have seen it.
    let mut agent = at(&a, Place::Agent).await;
    assert_eq!(code(&mut agent, &unlock).await, "login.agent");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_stays_logged_in_with_its_key() {
    let a = alone().await;
    let mut window = at(&a, Place::Nowhere).await;
    let key = Request::Login(LoginAsk::Key);
    assert_eq!(code(&mut window, &key).await, "login.needed");
    log_in(&mut window, PASSWORD, false).await.unwrap();
    let Ok(Reply::Login(LoginReply::Key { key })) = window.request(&key).await else {
        panic!("no key");
    };
    let show = |key: &Secret| LoginAsk::Use { key: key.clone() };
    let mut next = at(&a, Place::Nowhere).await;
    assert!(state(&mut next, show(&key)).await.unwrap().logged_in);
    assert_eq!(code(&mut next, &change()).await, "done");
    let mut other = at(&a, Place::Nowhere).await;
    let guessed = secret(&"0".repeat(64));
    assert!(!state(&mut other, show(&guessed)).await.unwrap().logged_in);
    let mut out = at(&a, terminal("one")).await;
    state(&mut out, LoginAsk::Out { everywhere: true })
        .await
        .unwrap();
    assert!(!is_in(&mut next).await);
}

/// How many groups are on the disk of a machine. A second one is there while it goes from
/// one to the other.
fn groups(machine: &Machine) -> usize {
    let Ok(all) = std::fs::read_dir(machine.folder.path().join("data/own")) else {
        return 0;
    };
    let is_whole = |one: &std::fs::DirEntry| one.path().join("session.json").exists();
    all.flatten().filter(is_whole).count()
}

/// Two machines with one password come into one group a moment after they met.
#[tokio::test(flavor = "multi_thread")]
async fn murmur_can_stop_while_a_machine_goes_into_the_group() {
    let mut tries = tokio::task::JoinSet::new();
    for _ in 0..12 {
        tries.spawn(async {
            let addresses = Addresses::default();
            let mut a = Machine::start(&addresses).await;
            let mut b = Machine::start(&addresses).await;
            a.create("alpha").await;
            // So many at once can be too much for a slow computer. Others then show it.
            b.join("beta", PASSWORD).await.ok()?;
            let end = tokio::time::Instant::now() + Duration::from_secs(10);
            while tokio::time::Instant::now() < end {
                if let Some(goes) = [&mut a, &mut b].into_iter().find(|one| groups(one) > 1) {
                    goes.stop().await;
                    goes.resume().await;
                    return Some(is_in(&mut goes.client().await).await);
                }
                tokio::task::yield_now().await;
            }
            None
        });
    }
    let tries = tries.join_all().await;
    assert!(tries.contains(&Some(true)), "{tries:?}");
    assert!(!tries.contains(&Some(false)), "{tries:?}");
}
