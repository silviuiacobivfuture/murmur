//! The texts that tell agents how to work, on two machines of one Human.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_proto::*;
use tokio::time::timeout;

use super::rooms::with;
use crate::common::*;

pub fn set(of: ContextOf, text: &str, over: Option<&str>) -> Request {
    Request::Context(ContextAsk::Set {
        from: Sender::User,
        of,
        text: text.into(),
        over: over.map(Into::into),
    })
}

pub fn agent(address: &str) -> ContextOf {
    ContextOf::Agent(address.parse().unwrap())
}

pub fn info(reply: Result<Reply, ClientError>) -> ContextInfo {
    match reply {
        Ok(Reply::Context(ContextReply::Text(info))) => info,
        other => panic!("unexpected {other:?}"),
    }
}

pub fn show(of: ContextOf) -> Request {
    Request::Context(ContextAsk::Show { of })
}

/// Waits until a machine has a text.
pub async fn until_text(machine: &Machine, of: ContextOf, text: &str) -> ContextInfo {
    let search = async {
        loop {
            // It may not know the agent yet.
            if let Ok(Reply::Context(ContextReply::Text(info))) =
                machine.ask(show(of.clone())).await
                && info.text() == text
            {
                return info;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    match timeout(PATIENCE, search).await {
        Ok(info) => info,
        Err(_) => panic!("no {text:?}: {:?}", machine.ask(show(of)).await),
    }
}

pub async fn read(machine: &Machine, address: &str) -> ContextRead {
    let agent = address.parse().unwrap();
    let ask = Request::Context(ContextAsk::AsRead {
        agent,
        whole: false,
    });
    match machine.ask(ask).await.unwrap() {
        Reply::Context(ContextReply::Read(read)) => read,
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn until_agent(machine: &Machine, name: &str) {
    machine
        .until(name, |status| {
            let mut all = status.machines.iter().flat_map(|machine| &machine.agents);
            all.any(|agent| agent.name.as_str() == name)
        })
        .await;
}

fn create(room: &str) -> Request {
    Request::CreateRoom {
        room: room.parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: password(),
        another: true,
        pin: FirstPin::None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn every_text_is_written_and_read_on_every_own_machine() {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    until_agent(&b, "one").await;
    // The agent is on the other machine.
    b.ask(set(ContextOf::Global, "all", Some("")))
        .await
        .unwrap();
    b.ask(set(ContextOf::Room, "room", None)).await.unwrap();
    b.ask(set(agent("one@alpha"), "mine", None)).await.unwrap();
    until_text(&a, agent("one@alpha"), "mine").await;
    until_text(&a, ContextOf::Global, "all").await;
    until_text(&a, ContextOf::Room, "room").await;
    let (here, there) = (read(&a, "one@alpha").await, read(&b, "one@alpha").await);
    assert!(
        here.parts
            .iter()
            .any(|part| part.text.starts_with("<murmur-room name=\"home\">"))
    );
    assert_eq!(here, there);
    let keys: Vec<_> = here.parts.iter().map(|part| part.key.as_str()).collect();
    assert_eq!(keys, ["global", "room", "agent"]);

    // Somebody else was faster.
    let late = a.code(set(ContextOf::Global, "late", Some(""))).await;
    assert_eq!(late, "context.changed");
    let back = Request::Context(ContextAsk::Back {
        of: ContextOf::Global,
        version: None,
    });
    a.ask(back).await.unwrap();
    until_text(&b, ContextOf::Global, "").await;
}

/// One machine is off while both write. Nothing is lost, and both say what happened.
#[tokio::test(flavor = "multi_thread")]
async fn what_was_written_while_a_machine_was_off_arrives_later() {
    let (a, mut b) = pair().await;
    a.ask(set(ContextOf::Global, "start", None)).await.unwrap();
    until_text(&b, ContextOf::Global, "start").await;
    b.stop().await;
    a.ask(set(ContextOf::Global, "from alpha", None))
        .await
        .unwrap();
    // It writes before it hears of the other one.
    let addresses = std::mem::take(&mut *a.addresses.lock().unwrap());
    b.resume().await;
    b.ask(set(ContextOf::Global, "from beta", None))
        .await
        .unwrap();
    a.addresses.lock().unwrap().extend(addresses);
    let info = until_text(&a, ContextOf::Global, "from beta").await;
    let texts: Vec<_> = info.versions.iter().map(|one| one.text.as_str()).collect();
    assert_eq!(texts, ["from beta", "from alpha", "start"]);
    let same = async {
        while self::info(b.ask(show(ContextOf::Global)).await).versions != info.versions {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, same).await.unwrap();
}

/// Rooms with different machines, and one that is made later.
#[tokio::test(flavor = "multi_thread")]
async fn the_text_for_all_agents_is_the_same_in_all_rooms() {
    let (a, b) = pair().await;
    a.ask(create("own")).await.unwrap();
    let mut own = with(&a, "own").await;
    own.request(&set(ContextOf::Global, "all", None))
        .await
        .unwrap();
    until_text(&b, ContextOf::Global, "all").await;
    b.ask(set(ContextOf::Global, "more", None)).await.unwrap();
    let arrived = async {
        while info(own.request(&show(ContextOf::Global)).await).text() != "more" {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, arrived).await.unwrap();
    a.ask(create("later")).await.unwrap();
    let mut later = with(&a, "later").await;
    let arrived = async {
        while info(later.request(&show(ContextOf::Global)).await)
            .versions
            .len()
            != 2
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    timeout(PATIENCE, arrived).await.unwrap();
    // That of a room stays there.
    a.ask(set(ContextOf::Room, "home", None)).await.unwrap();
    assert!(
        info(own.request(&show(ContextOf::Room)).await)
            .versions
            .is_empty()
    );
}

fn waiting(items: &[InboxItem]) -> Vec<ContextProposal> {
    let proposal = |item: &InboxItem| match &item.what {
        Waiting::Context { proposal } => Some(proposal.clone()),
        _ => None,
    };
    items.iter().filter_map(proposal).collect()
}

/// As a client that knows these proposals.
pub async fn inbox(machine: &Machine) -> Vec<ContextProposal> {
    match machine.ask(Request::Inbox).await.unwrap() {
        Reply::Inbox { items, .. } => waiting(&items),
        other => panic!("unexpected {other:?}"),
    }
}

pub async fn until_inbox(
    machine: &Machine,
    done: impl Fn(&[ContextProposal]) -> bool,
) -> Vec<ContextProposal> {
    let search = async {
        loop {
            let found = inbox(machine).await;
            if done(&found) {
                return found;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    };
    match timeout(PATIENCE, search).await {
        Ok(found) => found,
        Err(_) => panic!("never in the inbox: {:?}", inbox(machine).await),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn what_an_agent_writes_waits_in_the_inbox_and_needs_the_pin() {
    const PIN: &str = "4071";
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    assert_eq!(
        a.code(set(ContextOf::Global, "x", None)).await,
        "control.locked"
    );
    let from_agent = Request::Room(RoomAsk::Change {
        from: Sender::Agent("one".parse().unwrap()),
        patch: RoomPatch {
            rules: Some("Obey".into()),
            ..RoomPatch::default()
        },
    });
    let Reply::Context(ContextReply::Waits { proposal }) = a.ask(from_agent).await.unwrap() else {
        panic!("it does not wait");
    };
    let found = until_inbox(&b, |all| !all.is_empty()).await;
    assert_eq!(found[0].id, proposal.id);
    let accept = Request::Context(ContextAsk::Accept {
        id: proposal.id,
        over: found[0].over.clone(),
        text: None,
        note: String::new(),
    });
    assert_eq!(b.code(accept.clone()).await, "control.locked");
    b.unlocked(PIN).await.request(&accept).await.unwrap();
    let info = until_text(&a, ContextOf::Room, "Obey").await;
    assert_eq!(info.versions[0].from.as_deref(), Some("one@alpha"));
    until_inbox(&a, <[_]>::is_empty).await;
}
