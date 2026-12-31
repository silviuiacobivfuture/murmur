//! What a program that a Claude left running tries, in a terminal without a login.

use std::net::SocketAddr;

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
