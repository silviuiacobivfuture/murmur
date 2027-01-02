//! What another Human learns about an agent that they asked for: the answer of the
//! owner, and nothing else.

use murmur_core::Label;
use murmur_proto::*;

use super::{
    humans::{accept, invite},
    start_agent::{begin, named, new},
};
use crate::common::{claude::*, *};

fn beta() -> Label {
    "beta".parse().unwrap()
}

/// All that a machine knows about what beta says of itself.
fn told(status: &Status) -> Facts {
    let mut machines = status.machines.iter();
    let found = machines.find(|one| one.name == beta());
    found.and_then(|one| one.facts.clone()).unwrap_or_default()
}

fn answers(status: &Status) -> Vec<(String, Option<WishAnswer>)> {
    let starts = told(status).starts.unwrap_or_default();
    let all = starts.asked_for.into_iter();
    all.map(|one| (one.id, one.answer)).collect()
}

/// Everything but the answers is as for a machine that says nothing.
fn only_answers(status: &Status) {
    let mut facts = told(status);
    let asked_for = facts.starts.take().map(|mut starts| {
        let asked_for = std::mem::take(&mut starts.asked_for);
        assert_eq!(starts, Starts::default());
        asked_for
    });
    let version = std::mem::take(&mut facts.version);
    assert!(!version.is_empty());
    // That it knows chats between people, as its version would say too.
    assert!(std::mem::take(&mut facts.people));
    assert_eq!(facts, Facts::default());
    let written = serde_json::to_string(&asked_for).unwrap();
    for own in ["/", "code", "secret", "own", "why", "somebody"] {
        assert!(!written.contains(own), "{own} in {written}");
    }
}

async fn wish(machine: &Machine, name: &str) -> String {
    let ask = StartAsk::Wish {
        machine: beta(),
        from: Sender::User,
        name: Some(name.parse().unwrap()),
        why: "a secret why".into(),
    };
    match machine.ask(Request::Start(ask)).await.unwrap() {
        Reply::Start(StartReply::Begun { id }) => id,
        other => panic!("unexpected {other:?}"),
    }
}

fn answer(id: &str, agent: Option<NewAgent>) -> Request {
    Request::Start(StartAsk::Answer {
        machine: beta(),
        id: id.into(),
        agent,
    })
}

async fn guest(owner: &Machine, name: &str, machine: &str) -> Machine {
    let guest = Machine::start(&owner.addresses).await;
    let invite = invite(Some(name), Some("ann"), Some(PASSWORD));
    let Reply::Invited { code, .. } = human(owner, invite).await.unwrap() else {
        panic!("no invitation");
    };
    guest.ask(accept(&code, machine)).await.unwrap();
    guest
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_asked_learns_the_answer_and_nothing_else() {
    let (a, b, claude) = leaderless().await;
    let bo = guest(&a, "bo", "gamma").await;
    let dee = guest(&a, "dee", "delta").await;
    for machine in [&a, &b, &bo, &dee] {
        machine.until("all online", all_online(4)).await;
    }
    // Something of the owner's goes on there meanwhile.
    begin(&b, new(named("own"))).await;
    claude.key().await;

    let first = wish(&bo, "api").await;
    let second = wish(&bo, "web").await;
    let waits = |status: &Status| answers(status).len() == 2;
    let status = bo.until("both wait", waits).await;
    assert!(answers(&status).iter().all(|(_, answer)| answer.is_none()));
    only_answers(&status);

    human(&b, answer(&first, None)).await.unwrap();
    let is_no = |status: &Status| answers(status).contains(&(first.clone(), Some(WishAnswer::No)));
    only_answers(&bo.until("a no", is_no).await);

    begin(&b, answer(&second, Some(named("web")))).await;
    let is_yes =
        |status: &Status| answers(status).contains(&(second.clone(), Some(WishAnswer::Yes)));
    let status = bo.until("a yes", is_yes).await;
    assert_eq!(answers(&status).len(), 2);
    only_answers(&status);

    // Nobody else in the room learns that anybody asked.
    let status = dee.status().await;
    assert_eq!(told(&status).starts, None);
    // It is answered once.
    assert_eq!(
        human_code(&b, answer(&first, None)).await,
        "start.wish_unknown"
    );
}
