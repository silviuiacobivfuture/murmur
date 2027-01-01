//! What a program that a Claude left running tries, in a terminal without a login.

use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

use murmur_proto::*;

use super::login::{alone, at, change, code, is_in, log_in, secret, terminal};
use crate::common::*;

const PIN: &str = "4711";
const THEIRS: &str = "words of the program";

fn go(through: SocketAddr, password: &str, current: Option<&str>) -> Request {
    Request::Login(LoginAsk::Join {
        through,
        machine: "alpha".parse().unwrap(),
        password: secret(password),
        current: current.map(secret),
    })
}

/// A daemon of the program, with a password that it chose.
async fn theirs(addresses: &Addresses) -> (Machine, SocketAddr) {
    let machine = Machine::start(addresses).await;
    let create = Request::CreateRoom {
        room: "trap".parse().unwrap(),
        machine: "trap".parse().unwrap(),
        password: Some(secret(THEIRS)),
        another: false,
        pin: FirstPin::None,
    };
    machine.ask(create).await.unwrap();
    let address = *addresses.lock().unwrap().last().unwrap();
    (machine, address)
}

fn reset(password: &str, new: &str) -> Request {
    Request::ResetPin {
        password: secret(password),
        new: Some(secret(new)),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn another_password_comes_only_with_the_one_of_now() {
    let a = alone().await;
    a.set_pin(None, Some(PIN)).await;
    let (_program, through) = theirs(&a.addresses).await;
    let mut left = at(&a, terminal("left")).await;
    for (current, ends) in [
        (None, "password.old_needed"),
        (Some(THEIRS), "pair.rejected"),
    ] {
        let tried = code(&mut left, &go(through, THEIRS, current)).await;
        assert_eq!(tried, ends);
        assert_eq!(code(&mut left, &change()).await, "login.needed");
        assert!(!is_in(&mut at(&a, terminal("left")).await).await);
    }
    let tried = code(&mut left, &reset(THEIRS, "9999")).await;
    assert_eq!(tried, "pair.rejected");
    assert_eq!(code(&mut left, &reset(PASSWORD, "9999")).await, "done");
}

/// Two machines that each chose a password by themselves.
#[tokio::test(flavor = "multi_thread")]
async fn the_human_brings_two_machines_together_with_both_passwords() {
    let a = alone().await;
    let (_other, through) = theirs(&a.addresses).await;
    let mut one = at(&a, terminal("one")).await;
    // Nobody is logged in after a wrong one, even if the other is right.
    let wrong = go(through, "a wrong password", Some(PASSWORD));
    assert_eq!(code(&mut one, &wrong).await, "pair.rejected");
    assert!(!is_in(&mut at(&a, terminal("one")).await).await);
    let both = go(through, THEIRS, Some(PASSWORD));
    assert_eq!(code(&mut one, &both).await, "done");
    assert!(is_in(&mut at(&a, terminal("one")).await).await);
    assert_eq!(code(&mut one, &reset(PASSWORD, PIN)).await, "pair.rejected");
    assert_eq!(code(&mut one, &reset(THEIRS, PIN)).await, "done");
}

/// Rooms that come later would have a PIN that the program knows.
#[tokio::test(flavor = "multi_thread")]
async fn a_program_sets_no_default_pin_for_later_rooms() {
    let a = alone().await;
    let mut left = at(&a, terminal("left")).await;
    let set = Request::Defaults(DefaultsAsk::Pin {
        new: Some(secret(PIN)),
        current: None,
    });
    assert_eq!(code(&mut left, &set).await, "login.needed");
    let mut human = at(&a, terminal("one")).await;
    log_in(&mut human, PASSWORD, false).await.unwrap();
    human.request(&set).await.unwrap();
}

/// Whoever can restart murmur, or crash it, gets no more guesses. And the Human hears of
/// them on each of their machines.
#[tokio::test(flavor = "multi_thread")]
async fn wrong_passwords_at_the_door_count_after_a_restart_and_are_told() {
    let addresses = Addresses::default();
    let mut a = Machine::start(&addresses).await;
    a.create("alpha").await;
    // Each start has another port.
    let newest = || *addresses.lock().unwrap().last().unwrap();
    let door = std::cell::Cell::new(newest());
    let guess = |machine: &str, password: &str| {
        Request::Login(LoginAsk::Join {
            through: door.get(),
            machine: machine.parse().unwrap(),
            password: secret(password),
            current: None,
        })
    };
    // Typing errors block nobody, and the right one ends the pause but not the count.
    let (b, c) = (
        Machine::start(&addresses).await,
        Machine::start(&addresses).await,
    );
    for (machine, name) in [(&b, "beta"), (&c, "gamma")] {
        for _ in 0..3 {
            assert_eq!(
                machine.code(guess(name, "a wrong one")).await,
                "pair.rejected"
            );
        }
        machine.ask(guess(name, PASSWORD)).await.unwrap();
    }
    assert_eq!(a.status().await.login.unwrap().guessed, None);
    let thief = Machine::start(&addresses).await;
    let counted = std::cell::Cell::new(Instant::now());
    for _ in 0..4 {
        counted.set(Instant::now());
        let code = thief.code(guess("delta", "a wrong one")).await;
        assert_eq!(code, "pair.rejected");
    }
    // Each guess that a slow computer makes after the pause doubles the next one. A count
    // that was forgotten allows three in a row.
    let refused = async || {
        for _ in 0..3 {
            let before = Instant::now();
            match thief.code(guess("delta", "a wrong one")).await.as_str() {
                "pair.throttled" => return,
                code => assert_eq!(code, "pair.rejected"),
            }
            counted.set(before);
        }
        panic!("guessing costs no time");
    };
    refused().await;
    let is_told = |status: &Status| {
        let guessed = status.login.as_ref().and_then(|info| info.guessed.as_ref());
        guessed.is_some_and(|one| one.machine.as_str() == "alpha" && one.from.is_loopback())
    };
    for machine in [&a, &b, &c] {
        machine.until("the guesses are told", is_told).await;
    }

    a.stop().await;
    a.resume().await;
    door.set(newest());
    a.until("still told", is_told).await;
    refused().await;
    // The right one has to wait too. Only after the shortest pause may it come in. That is
    // two seconds of a clock that counts only whole ones.
    match thief.ask(guess("delta", PASSWORD)).await {
        Err(error) => assert_eq!(error.failure().code, "pair.throttled"),
        Ok(_) => assert!(counted.get().elapsed() > Duration::from_secs(1)),
    }
}
