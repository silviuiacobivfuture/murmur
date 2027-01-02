//! Changing the password and the PIN, and guessing them.

use crate::common::{
    Machine, PASSWORD, all_online, pair,
    raw::{Raw, hello, now, say},
};
use murmur_client::Client;
use murmur_core::{Policy, PolicySource, Resolved};
use murmur_pair::{Verifier, hash_pin};
use murmur_proto::{AgentInfo, AgentStatus, PeerMessage, Request, Secret, Status};

const HOUR: u64 = 60 * 60 * 1000;

fn secret(text: &str) -> Secret {
    Secret(text.into())
}

fn set(current: Option<&str>, new: Option<&str>) -> Request {
    Request::SetPin {
        current: current.map(secret),
        new: new.map(secret),
        password: crate::common::password(),
    }
}

fn unlock(pin: &str) -> Request {
    Request::Unlock { pin: secret(pin) }
}

fn protected() -> Request {
    Request::RenameMachine {
        machine: "alpha".parse().unwrap(),
        name: "alpha".parse().unwrap(),
    }
}

async fn code(client: &mut Client, request: Request) -> String {
    client.request(&request).await.unwrap_err().failure().code
}

fn marker() -> AgentInfo {
    AgentInfo {
        name: "marker".parse().unwrap(),
        title: String::new(),
        status: AgentStatus::Idle,
        policy: Resolved {
            policy: Policy::Ask,
            source: PolicySource::Default,
        },
        folder: String::new(),
        activity: String::new(),
        since: 0,
        joined: 0,
        hue: None,
    }
}

/// Beta says that the password and the PIN changed at a time in the future.
/// What the Human does on alpha afterwards must work all the same.
#[tokio::test(flavor = "multi_thread")]
async fn a_change_works_whatever_stamps_other_machines_sent() {
    for ahead in [HOUR, u64::MAX / 2] {
        let (a, mut b) = pair().await;
        b.stop().await;
        a.until("beta offline", |s| !all_online(2)(s)).await;
        let address = a.addresses.lock().unwrap()[0];
        let raw = Raw::instead_of(&b);
        let peer = raw.connect(&a, address).await;
        let (mut send, _receive) = hello(&peer).await;
        let changed = now() + ahead;
        let verifier = Verifier::create("words from the future").unwrap();
        let hash = hash_pin("9999").unwrap();
        let believed = ahead == HOUR;
        let messages = [
            PeerMessage::Verifier {
                changed,
                bytes: verifier.to_bytes().to_vec(),
            },
            PeerMessage::Pin {
                changed,
                hash: Some(hash),
            },
        ];
        for message in &messages {
            say(&mut send, message).await;
        }
        // Once alpha knows this, it has seen the messages before it too.
        say(&mut send, &PeerMessage::Agents(vec![marker()])).await;
        let has_marker = |s: &Status| s.machines.iter().any(|m| !m.agents.is_empty());
        let status = a.until("everything heard", has_marker).await;
        assert_eq!(status.pin_set, believed);
        let current = believed.then_some("9999");
        a.ask(set(current, Some("4071"))).await.unwrap();
        a.ask(set(Some("4071"), None)).await.unwrap();
        assert!(!a.status().await.pin_set);
        let password = secret("completely new words");
        a.ask(Request::ChangePassword {
            password,
            current: Some(secret(PASSWORD)),
        })
        .await
        .unwrap();

        // Said again, the old values change nothing.
        for message in &messages {
            say(&mut send, message).await;
        }
        say(&mut send, &PeerMessage::Agents(Vec::new())).await;
        a.until("everything heard again", |s| !has_marker(s)).await;
        let c = Machine::start(&a.addresses).await;
        for old in [PASSWORD, "words from the future"] {
            let refused = c.join_at(address, "gamma", old).await.unwrap_err();
            assert_eq!(refused.failure().code, "pair.rejected");
        }
        let joined = c.join_at(address, "gamma", "completely new words").await;
        joined.unwrap();
        assert!(!a.status().await.pin_set);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pin_applies_at_once_and_guessing_survives_no_restart() {
    let mut a = Machine::start(&Default::default()).await;
    a.create("alpha").await;
    // Unlocked while there was no PIN, so this proves nothing.
    let mut early = a.client().await;
    early.request(&unlock("0000")).await.unwrap();
    early.request(&protected()).await.unwrap();
    a.ask(set(None, Some("4071"))).await.unwrap();
    assert_eq!(code(&mut early, protected()).await, "control.locked");
    early.request(&unlock("4071")).await.unwrap();
    early.request(&protected()).await.unwrap();
    // A new PIN locks it again.
    a.ask(set(Some("4071"), Some("5082"))).await.unwrap();
    assert_eq!(code(&mut early, protected()).await, "control.locked");

    let mut codes = Vec::new();
    while codes.last().is_none_or(|code| code == "pin.wrong") {
        codes.push(a.code(unlock("0000")).await);
        assert!(codes.len() < 10, "{codes:?}");
    }
    assert_eq!(codes.last().unwrap(), "pair.throttled");
    drop(early);
    a.stop().await;
    a.resume().await;
    // The first pause is only two seconds, which a busy computer can need to
    // restart. A forgotten count would allow three more guesses.
    let first = a.code(unlock("0000")).await;
    if first != "pair.throttled" {
        assert_eq!(first, "pin.wrong");
        assert_eq!(a.code(unlock("5082")).await, "pair.throttled");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_forgotten_pin_is_reset_with_the_password_only() {
    let (a, b) = pair().await;
    a.ask(set(None, Some("4071"))).await.unwrap();
    b.until("PIN known", |s| s.pin_set).await;
    let reset = |password: &str, new: Option<&str>| Request::ResetPin {
        password: secret(password),
        new: new.map(secret),
    };
    // Also while the PIN itself may not be tried.
    while a.code(unlock("0000")).await == "pin.wrong" {}
    assert_eq!(
        a.code(reset("wrong horse battery", None)).await,
        "pair.rejected"
    );
    assert!(a.status().await.pin_set);
    a.ask(reset(PASSWORD, Some("5082"))).await.unwrap();
    a.client().await.request(&unlock("5082")).await.unwrap();
    a.ask(reset(PASSWORD, None)).await.unwrap();
    b.until("PIN gone everywhere", |s| !s.pin_set).await;

    // Guessing the password this way is limited as well.
    let mut codes = Vec::new();
    while codes.last().is_none_or(|code| code == "pair.rejected") {
        codes.push(a.code(reset("wrong horse battery", None)).await);
        assert!(codes.len() < 10, "{codes:?}");
    }
    assert_eq!(codes.last().unwrap(), "pair.throttled");
}
