//! A project belongs to one room, also on a machine that is in several.

use murmur_client::Client;
use murmur_proto::{Change, FirstPin, NamedChange, Reply, Request, Secret, Sender, Status};

use super::changes::{PIN, answer, ask, seen, shop, with_pin};
use crate::common::Machine;

/// A second room on this machine, with an agent of its own.
async fn office_with_three(a: &Machine) -> Client {
    let create = Request::CreateRoom {
        room: "office".parse().unwrap(),
        machine: "alpha".parse().unwrap(),
        password: Some(Secret(crate::common::PASSWORD.into())),
        another: true,
        pin: FirstPin::New(Secret(PIN.into())),
    };
    let mut there = a.client().await;
    there.request(&create).await.unwrap();
    let enable = Request::EnableAgent {
        claude_session: "sc".into(),
        name: Some("three".parse().unwrap()),
        title: None,
        folder: "/c".into(),
        switch: false,
    };
    there.request(&enable).await.unwrap();
    let unlock = Request::Unlock {
        pin: Secret(PIN.into()),
    };
    there.request(&unlock).await.unwrap();
    there
}

fn in_shop(agent: &str) -> NamedChange {
    Change::Work {
        agent: agent.parse().unwrap(),
        project: Some(shop()),
    }
}

/// Two leads would hand out the same tasks.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_is_in_one_room_of_a_machine() {
    let (a, _b) = with_pin().await;
    a.ask(ask(Sender::User, in_shop("one@alpha")))
        .await
        .unwrap();
    let id = a.status().await.changes[0].clone();
    let yes = answer(id.id, true, seen(&id));
    a.unlocked(PIN).await.request(&yes).await.unwrap();

    let mut other = office_with_three(&a).await;
    let refused = other
        .request(&ask(Sender::User, in_shop("three@alpha")))
        .await;
    let refused = refused.unwrap_err().failure();
    assert_eq!(refused.code, "project.elsewhere");
    assert!(refused.message.contains("home"), "{}", refused.message);
}

/// A machine that is not in the other room cannot know of it, so the one in both
/// tells the Human, in both.
#[tokio::test(flavor = "multi_thread")]
async fn a_project_that_got_into_two_rooms_is_a_problem() {
    let (a, b) = with_pin().await;
    let mut office = office_with_three(&a).await;
    let status = async |there: &mut Client| match there.request(&Request::Status).await {
        Ok(Reply::Status(status)) => status,
        other => panic!("{other:?}"),
    };
    office
        .request(&ask(Sender::User, in_shop("three@alpha")))
        .await
        .unwrap();
    let asked = status(&mut office).await.changes[0].clone();
    let yes = answer(asked.id, true, seen(&asked));
    office.request(&yes).await.unwrap();
    assert!(status(&mut office).await.problems.is_empty());

    let known = |s: &Status| {
        s.machines
            .iter()
            .any(|m| !m.is_this && !m.agents.is_empty())
    };
    b.until("one is known", known).await;
    b.ask(ask(Sender::User, in_shop("one@alpha")))
        .await
        .unwrap();
    let asked = b.status().await.changes[0].clone();
    let yes = answer(asked.id, true, seen(&asked));
    b.unlocked(PIN).await.request(&yes).await.unwrap();
    let clash = |s: &Status| s.problems.iter().any(|one| one.code == "project.elsewhere");
    a.until("the problem", clash).await;
    assert!(clash(&status(&mut office).await));
}
