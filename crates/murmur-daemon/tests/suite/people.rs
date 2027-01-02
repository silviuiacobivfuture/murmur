//! What people write to each other, between whole daemons. alpha and beta belong to ann,
//! gamma to bo.

use murmur_client::place::Place;
use murmur_proto::{
    HumanInfo, PeopleAsk, PeopleReply, PersonChat, PersonLine, PersonState, Reply, Request, Status,
};

use super::{
    humans::office,
    login::{at, code},
};
use crate::common::*;

fn write(to: &str, text: &str) -> Request {
    Request::People(PeopleAsk::Write {
        to: to.parse().unwrap(),
        text: text.into(),
        files: vec![],
        reply_to: None,
    })
}

fn talk(with: &str) -> Request {
    Request::People(PeopleAsk::Talk {
        with: with.parse().unwrap(),
        before: None,
        limit: 100,
    })
}

async fn lines(machine: &Machine, with: &str) -> Vec<PersonLine> {
    match machine.ask(talk(with)).await.unwrap() {
        Reply::People(PeopleReply::Talk { lines, .. }) => lines,
        other => panic!("{other:?}"),
    }
}

fn chat(status: &Status, with: &str) -> PersonChat {
    let is_it = |human: &&HumanInfo| {
        human
            .name
            .as_ref()
            .is_some_and(|name| name.as_str() == with)
    };
    let human = status.humans.iter().find(is_it);
    human.and_then(|human| human.chat.clone()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_message_arrives_everywhere_and_comes_back_as_read() {
    let (a, b, c) = office().await;
    a.ask(write("bo", "Lunch at ten?")).await.unwrap();
    c.until("it arrived", |status| chat(status, "ann").unread == 1)
        .await;
    // It is on the other machine of the one who wrote it, and is no news there.
    b.until("it is known", |status| chat(status, "bo").last_at.is_some())
        .await;
    assert_eq!(chat(&b.status().await, "bo").unread, 0);

    let with = "ann".parse().unwrap();
    c.ask(Request::People(PeopleAsk::Seen { with }))
        .await
        .unwrap();
    c.until("it was read", |status| chat(status, "ann").unread == 0)
        .await;
    let read = async {
        while lines(&b, "bo").await[0].state != PersonState::Read {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    let limit = std::time::Duration::from_secs(20);
    tokio::time::timeout(limit, read).await.unwrap();
}

/// Neither its tools nor the command line in its shell.
#[tokio::test(flavor = "multi_thread")]
async fn an_agent_can_do_none_of_it_and_finds_nothing() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    c.ask(write("ann", "a secret for ann")).await.unwrap();
    a.until("it arrived", |status| chat(status, "bo").unread == 1)
        .await;
    let (with, who) = ("bo".parse().unwrap(), "bo".parse().unwrap());
    for request in [
        talk("bo"),
        write("bo", "I am ann"),
        Request::People(PeopleAsk::Seen { with }),
        Request::People(PeopleAsk::Block { who, blocked: true }),
    ] {
        let mut agent = at(&a, Place::Agent).await;
        assert_eq!(code(&mut agent, &request).await, "login.agent");
    }
    let history = Request::History {
        before: None,
        limit: 100,
        with: None,
    };
    for request in [history, Request::Status, Request::Inbox] {
        let reply = a.ask(request).await.unwrap();
        let all = serde_json::to_string(&reply).unwrap();
        assert!(!all.contains("a secret for ann"), "{all}");
    }
    assert_eq!(a.receive("sa").await.len(), 0);
    assert_eq!(chat(&a.status().await, "bo").unread, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn what_a_blocked_person_writes_waits_until_they_may_write_again() {
    let (a, b, c) = office().await;
    let block = |blocked| {
        let who = "bo".parse().unwrap();
        Request::People(PeopleAsk::Block { who, blocked })
    };
    a.ask(block(true)).await.unwrap();
    // What arrives on a machine that did not hear of it yet stays.
    b.until("beta knows", |s| chat(s, "bo").is_blocked).await;
    c.ask(write("ann", "are you there")).await.unwrap();
    let back = a.ask(write("bo", "no")).await;
    assert!(back.is_err(), "{back:?}");
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(lines(&a, "bo").await.is_empty());
    assert_eq!(lines(&c, "ann").await[0].state, PersonState::Waits);
    a.ask(block(false)).await.unwrap();
    a.until("it arrived", |status| chat(status, "bo").unread == 1)
        .await;
}
