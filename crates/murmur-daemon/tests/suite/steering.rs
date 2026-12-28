//! Questions, reasons and permissions between two real daemons.

use murmur_client::ClientError;
use murmur_proto::{Delivery, EntryId, Event, Item, Reply, Request, Secret, Sender};

use crate::common::{Machine, PATIENCE, items, pair};

fn send(from: Sender, to: &str, together: bool) -> Request {
    Request::Send {
        from,
        to: to.parse().unwrap(),
        text: "Please check".into(),
        files: vec![],
        reply_to: None,
        why: "it blocks the release".into(),
        next: "I merge it".into(),
        together,
    }
}

fn one() -> Sender {
    Sender::Agent("one".parse().unwrap())
}

async fn sent(machine: &Machine, request: Request) -> EntryId {
    let Reply::Sent { messages } = machine.ask(request).await.unwrap() else {
        panic!("not sent")
    };
    messages[0].id
}

async fn agents() -> (Machine, Machine) {
    let (a, b) = pair().await;
    a.enable("sa", "One").await;
    b.enable("sb", "Two").await;
    a.until("both agents", |s| {
        s.machines.iter().all(|m| !m.agents.is_empty())
    })
    .await;
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_sees_why_and_can_say_what_to_do_instead() {
    let (a, b) = agents().await;
    let id = sent(&a, send(one(), "two@beta", false)).await;
    let status = b.until("a request", |s| !s.approvals.is_empty()).await;
    let reason = status.approvals[0].reason.clone().unwrap();
    assert_eq!(reason.why, "it blocks the release");
    assert_eq!(reason.next, "I merge it");
    let deny = Request::Decide {
        message: id,
        allow: false,
        note: "Ask me first.".into(),
    };
    b.ask(deny).await.unwrap();
    let wait = Request::Wait {
        claude_session: "sa".into(),
    };
    let told = items(a.ask(wait).await.unwrap());
    let Event::Message(told) = &told[0].event else {
        panic!("not a message")
    };
    assert_eq!(told.from, Sender::User);
    assert!(told.text.ends_with("Ask me first."), "{}", told.text);
}

#[tokio::test(flavor = "multi_thread")]
async fn agents_work_together_on_a_task_that_allows_it() {
    let (a, b) = agents().await;
    a.ask(send(Sender::User, "one@alpha", true)).await.unwrap();
    let task = a.receive("sa").await[0].id;
    // The daemon learns just after the agent did that it has the message.
    let given = async {
        let newest = || Request::History {
            before: None,
            limit: 20,
            with: None,
        };
        let is_done = |item: &Item| item.id == task && item.state == Some(Delivery::Delivered);
        while !items(a.ask(newest()).await.unwrap()).iter().any(is_done) {
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
    };
    tokio::time::timeout(PATIENCE, given).await.unwrap();
    sent(&a, send(one(), "two@beta", false)).await;
    let wait = Request::Wait {
        claude_session: "sb".into(),
    };
    let received = items(b.ask(wait).await.unwrap());
    assert_eq!(received[0].state, Some(Delivery::Ready));
    assert!(b.status().await.approvals.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_question_is_answered_from_another_machine() {
    let (a, b) = agents().await;
    let ask = Request::AskUser {
        claude_session: "sa".into(),
        text: "Which branch?".into(),
        why: "both have the fix".into(),
        options: vec!["main".into(), "next".into()],
    };
    let Reply::Asked { question } = a.ask(ask).await.unwrap() else {
        panic!("not asked")
    };
    let status = b.until("the question", |s| !s.questions.is_empty()).await;
    assert_eq!(status.questions[0].id, question);
    let mut answer = send(Sender::User, "one@alpha", true);
    if let Request::Send { reply_to, .. } = &mut answer {
        *reply_to = Some(question);
    }
    b.ask(answer).await.unwrap();
    a.until("no question", |s| s.questions.is_empty()).await;
    assert_eq!(a.receive("sa").await.len(), 1);
}

/// A note is written in the Human's name, so it needs the PIN as well.
#[tokio::test(flavor = "multi_thread")]
async fn a_pin_protects_notes_and_the_choice_of_the_orchestrator() {
    let (a, _b) = agents().await;
    let pin = Request::SetPin {
        current: None,
        new: Some(Secret("4071".into())),
        password: crate::common::password(),
    };
    a.ask(pin).await.unwrap();
    let id = sent(&a, send(one(), "two@beta", false)).await;
    a.until("a request", |s| !s.approvals.is_empty()).await;
    let deny = |note: &str| Request::Decide {
        message: id,
        allow: false,
        note: note.into(),
    };
    let choose = Request::SetOrchestrator {
        agent: "two@beta".parse().unwrap(),
    };
    for request in [deny("Do this instead"), choose] {
        assert_eq!(a.code(request).await, "control.locked");
    }
    let denied: Result<_, ClientError> = a.ask(deny("")).await;
    denied.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn both_machines_agree_on_the_orchestrator() {
    let (a, b) = agents().await;
    for name in ["two@beta", "one@alpha"] {
        let agent = name.parse().unwrap();
        b.ask(Request::SetOrchestrator { agent }).await.unwrap();
        for machine in [&a, &b] {
            let chosen = |s: &murmur_proto::Status| {
                s.orchestrator
                    .as_ref()
                    .is_some_and(|o| o.to_string() == name)
            };
            machine.until(name, chosen).await;
        }
    }
}
