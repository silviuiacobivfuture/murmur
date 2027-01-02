//! The Human removes the lead: what screens say then, and who leads next.

use murmur_proto::{Leading, NextLead, Request, Status, Waiting};

use crate::common::{
    Machine,
    claude::{PIN, human, offline, quick},
    inbox::inbox,
    pair,
};

fn dismiss(next: Option<NextLead>) -> Request {
    Request::DismissAgent {
        agent: "one@alpha".parse().unwrap(),
        next,
    }
}

/// `one` on alpha leads, and `two` is on beta.
async fn room() -> (Machine, Machine) {
    let (mut a, mut b) = pair().await;
    for machine in [&mut a, &mut b] {
        machine.stop().await;
        machine.timing = quick();
        machine.resume().await;
    }
    a.enable("sa", "one").await;
    b.until("the lead", |s| s.lead.is_some()).await;
    b.enable("sb", "two").await;
    a.until("two", |s| {
        s.machines.iter().all(|one| !one.agents.is_empty())
    })
    .await;
    (a, b)
}

fn is_removed(status: &Status) -> bool {
    matches!(
        status.roles.leading,
        Leading::Away {
            removed: true,
            restartable: false,
            ..
        }
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_lead_is_not_away() {
    let (a, b) = room().await;
    a.ask(dismiss(None)).await.unwrap();
    // At once, since there is nobody to wait for.
    assert!(is_removed(&a.status().await));
    b.until("beta knows", is_removed).await;
    let all = inbox(&a).await;
    let asks = |what: &Waiting| matches!(what, Waiting::Leaderless { removed: true, .. });
    assert!(all.iter().any(|entry| asks(&entry.what)));
    // It joins again, and is an agent like any other.
    a.enable("sa", "one").await;
    assert!(is_removed(&a.status().await));
    // The card goes as soon as somebody leads.
    let agent = "one@alpha".parse().unwrap();
    a.ask(Request::SetLead { agent }).await.unwrap();
    let status = a.status().await;
    assert_eq!(status.roles.leading, Leading::Here);
    assert!(!inbox(&a).await.iter().any(|entry| asks(&entry.what)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_next_lead_is_chosen_with_the_removal() {
    let (a, b) = room().await;
    let next = NextLead::Agent("two@beta".parse().unwrap());
    a.ask(dismiss(Some(next))).await.unwrap();
    for machine in [&a, &b] {
        let status = machine
            .until("two leads", |s| {
                s.lead
                    .as_ref()
                    .is_some_and(|lead| lead.agent.as_str() == "two")
            })
            .await;
        assert_eq!(status.roles.leading, Leading::Here);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_for_now_asks_nothing() {
    let (a, _b) = room().await;
    // An older wish to wait for it is not meant.
    a.ask(Request::WaitForLead).await.unwrap();
    a.ask(dismiss(Some(NextLead::Nobody))).await.unwrap();
    let status = a.status().await;
    assert!(matches!(
        status.roles.leading,
        Leading::Waiting { removed: true, .. }
    ));
    let all = inbox(&a).await;
    let asks = |what: &Waiting| matches!(what, Waiting::Leaderless { .. });
    assert!(!all.iter().any(|entry| asks(&entry.what)));
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_is_removed_for_a_next_one_that_cannot_lead() {
    let (a, _b) = room().await;
    for next in ["one@alpha", "gone@beta"] {
        let next = NextLead::Agent(next.parse().unwrap());
        assert!(a.ask(dismiss(Some(next))).await.is_err());
    }
    let status = a.status().await;
    assert_eq!(status.lead.unwrap().to_string(), "one@alpha");
    assert_eq!(status.machines[0].agents.len(), 1);
}

/// An agent or a program cannot make itself the lead in this way.
#[tokio::test(flavor = "multi_thread")]
async fn it_needs_the_pin_as_any_choice_of_a_lead() {
    let (a, _b) = room().await;
    let set = Request::SetPin {
        current: None,
        new: Some(murmur_proto::Secret(PIN.into())),
        password: crate::common::password(),
    };
    a.ask(set).await.unwrap();
    let next = || Some(NextLead::Agent("two@beta".parse().unwrap()));
    for next in [None, next(), Some(NextLead::Nobody)] {
        assert_eq!(a.code(dismiss(next)).await, "control.locked");
    }
    assert!(a.status().await.lead.is_some());
    human(&a, dismiss(next())).await.unwrap();
    assert!(
        a.status()
            .await
            .lead
            .is_none_or(|lead| lead.agent.as_str() == "two")
    );
}

/// A Claude that closed is away as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_closed_lead_is_still_away() {
    let (a, _b) = room().await;
    a.ask(offline("sa")).await.unwrap();
    a.until("away", |s| {
        matches!(s.roles.leading, Leading::Away { removed: false, .. })
    })
    .await;
}
