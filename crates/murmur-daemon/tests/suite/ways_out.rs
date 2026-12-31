//! The Human against somebody who took one of their machines, or who is a guest: they
//! are not shut out, and their guesses and their yes are not used up.

use murmur_proto::*;

use super::{
    changes::PIN,
    humans::office,
    ssh::{allow, code, with_pin},
};
use crate::common::{thief::Thief, *};

const THEIRS: &str = "9999";
const THEIR_WORDS: &str = "words of the thief";

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

fn unlock(text: &str) -> Request {
    Request::Unlock { pin: secret(text) }
}

fn remove(name: &str) -> Request {
    Request::RemoveMachine {
        machine: name.parse().unwrap(),
    }
}

/// The thief changes the PIN again as soon as the Human has reset it.
#[tokio::test(flavor = "multi_thread")]
async fn a_forged_pin_and_password_do_not_shut_the_human_out() {
    let (mut a, b) = with_pin().await;
    let mut thief = Thief::takes(&mut a, &b).await;
    thief.forge(&b, THEIRS, THEIR_WORDS).await;
    let reset = |password: &str| Request::ResetPin {
        password: secret(password),
        new: Some(secret(PIN)),
    };
    // The password is not kept in the room any more, so replacing it there does nothing.
    assert_eq!(b.code(reset(THEIR_WORDS)).await, "pair.rejected");
    b.ask(reset(PASSWORD)).await.unwrap();
    b.unlocked(PIN).await;

    thief.forge(&b, THEIRS, THEIR_WORDS).await;
    let mut human = b.client().await;
    assert_eq!(code(&mut human, unlock(PIN)).await, "pin.wrong");
    assert_eq!(code(&mut human, unlock(THEIR_WORDS)).await, "pin.wrong");
    assert_eq!(code(&mut human, remove("alpha")).await, "login.password");
    human.request(&unlock(PASSWORD)).await.unwrap();
    // It is no PIN, so it opens nothing.
    assert_eq!(code(&mut human, allow(None)).await, "control.locked");
    let change = |current: &str| Request::ChangePassword {
        password: secret("a new and long one"),
        current: Some(secret(current)),
    };
    assert_eq!(code(&mut human, change(THEIR_WORDS)).await, "pair.rejected");
    human.request(&remove("alpha")).await.unwrap();
    b.until("alpha is gone", |status| status.machines.len() == 1)
        .await;
    b.ask(reset(PASSWORD)).await.unwrap();
    b.unlocked(PIN).await;
}

/// Leaving works in the same way.
#[tokio::test(flavor = "multi_thread")]
async fn the_human_can_leave_a_room_with_a_forged_pin() {
    let (mut a, b) = with_pin().await;
    let mut thief = Thief::takes(&mut a, &b).await;
    thief.forge(&b, THEIRS, THEIR_WORDS).await;
    let mut human = b.client().await;
    human.request(&unlock(PASSWORD)).await.unwrap();
    human.request(&Request::Leave).await.unwrap();
    b.until_left().await;
}

/// A machine of another Human may ask for an agent, and for nothing else.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_learns_nothing_from_guesses_and_uses_none_up() {
    let (a, b, mut c) = office().await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    let guest = Thief::takes(&mut c, &b).await;
    let wish = PeerAsked::Start(StartAsk::Wish {
        machine: "beta".parse().unwrap(),
        from: Sender::User,
        name: None,
        why: "w".into(),
    });
    for guess in [PASSWORD, "a wrong long one"] {
        let answer = guest.ask(&wish, Some((Knows::Password, guess))).await;
        let is_begun = matches!(answer, PeerAnswer::Start(StartReply::Begun { .. }));
        assert!(is_begun, "{answer:?}");
    }
    for guess in 0..12 {
        let guess = format!("a wrong long one {guess}");
        guest.ask(&wish, Some((Knows::Password, &guess))).await;
    }
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(None)).await.unwrap();
}

/// A guest cannot remove a machine of the owner, and what it writes about that changes
/// nothing.
#[tokio::test(flavor = "multi_thread")]
async fn a_guest_cannot_end_a_yes() {
    let (a, b, mut c) = office().await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    let mut human = a.unlocked(PIN).await;
    human.request(&allow(None)).await.unwrap();
    let mut guest = Thief::takes(&mut c, &b).await;
    let removal = Event::MachineRemoved {
        machine: raw::Raw::id_of(&b),
        last: 0,
    };
    guest.writes(&c, &b, &[removal]).await;
    let look = Request::Ssh(SshAsk::Look {
        machine: "beta".parse().unwrap(),
    });
    let Reply::Ssh(info) = a.ask(look).await.unwrap() else {
        panic!("no answer");
    };
    assert!(info.allowed && !info.is_paused, "{info:?}");
}
