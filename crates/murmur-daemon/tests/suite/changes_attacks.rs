//! Machines and pages that try to say yes in the Human's place.

use std::time::Duration;

use murmur_core::Policy;
use murmur_proto::{
    AgentRef, ApprovalOf, Author, Change, EntryId, Event, Packed, Request, Sender, Status,
    TeamPatch,
};

use super::{
    changes::{PIN, ask, auto, one, policies, seen, waits, with_pin},
    humans::office,
};
use crate::common::{Machine, browser::Browser, liar::Liar, pages::with_page, raw::Raw};

fn yes(request: EntryId, members: Vec<AgentRef>) -> Event {
    Event::ChangeAnswered {
        request,
        allow: true,
        members,
    }
}

fn one_of(machine: &Machine) -> AgentRef {
    AgentRef {
        machine: Raw::id_of(machine),
        agent: "one".parse().unwrap(),
    }
}

/// A page in a room without a PIN is open to every program that pairs with it.
#[tokio::test(flavor = "multi_thread")]
async fn a_page_without_a_pin_loosens_nothing() {
    let [a] = with_page().await;
    a.enable("sa", "one").await;
    let page = Browser::pair(&a, "phone").await;
    for (path, body) in [
        (
            "policy",
            r#"{"scope":{"machine":"alpha"},"policy":"auto"}"#.to_owned(),
        ),
        (
            "policy",
            r#"{"scope":{"agent":{"agent":"one","machine":"alpha"}},"policy":"inbox"}"#.to_owned(),
        ),
    ] {
        let (status, answer) = page.post(path, &body).await;
        assert!(status >= 400, "{answer}");
        assert!(answer.contains("change.needs_pin"), "{answer}");
    }
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    let body = serde_json::json!({
        "ask": "answer", "id": asked.id, "allow": true, "seen": seen(&asked),
    });
    let (status, answer) = page.post("asks/change", &body.to_string()).await;
    assert!(
        status >= 400 && answer.contains("change.needs_pin"),
        "{answer}"
    );
    // Whoever the page says it is, it speaks for the Human.
    let body = serde_json::json!({
        "ask": "ask", "from": {"agent": "one"}, "change": auto("alpha"),
    });
    let (_, answer) = page.post("asks/change", &body.to_string()).await;
    assert!(answer.contains("change_waits"), "{answer}");
    assert_eq!(policies(&a.status().await), [Policy::Ask]);
}

/// It guesses the IDs of requests that will come, and says yes to all of them.
#[tokio::test(flavor = "multi_thread")]
async fn a_changed_machine_cannot_allow_what_was_not_asked_yet() {
    let (a, mut b) = with_pin().await;
    b.stop().await;
    let mut liar = Liar::instead_of(&b, &a).await;
    for sequence in 1..=200 {
        let author = Raw::id_of(&a);
        let guess = EntryId { author, sequence };
        liar.claim(yes(guess, vec![one_of(&a)])).await;
    }
    tokio::time::sleep(Duration::from_secs(1)).await;
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    assert!(asked.id.sequence <= 200);
    assert_eq!(a.status().await.changes.len(), 1);
    // Once it is removed, nothing that it signs counts any more.
    let remove = Request::RemoveMachine {
        machine: "beta".parse().unwrap(),
    };
    a.unlocked(PIN).await.request(&remove).await.unwrap();
    liar.claim(yes(asked.id, vec![one_of(&a)])).await;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let status = a.status().await;
    assert_eq!(
        (status.changes.len(), policies(&status)),
        (1, vec![Policy::Ask])
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_changed_machine_of_another_human_changes_nothing() {
    let (a, _b, mut c) = office().await;
    a.enable("sa", "one").await;
    let add = Change::Member {
        team: "shop".parse().unwrap(),
        agent: "one@alpha".parse().unwrap(),
        member: true,
        settings: Vec::new(),
    };
    a.ask(ask(Sender::User, add)).await.unwrap();
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    let before = a.status().await;
    c.stop().await;
    let mut liar = Liar::instead_of(&c, &a).await;
    let loose = Change::Approval {
        of: ApprovalOf::Team("shop".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    let request = liar
        .claim(Event::ChangeAsked {
            by: Author::Human,
            why: String::new(),
            change: Packed::new(&loose).unwrap(),
        })
        .await;
    let gone = TeamPatch {
        deleted: true,
        ..TeamPatch::default()
    };
    let machine = Raw::id_of(&a);
    let agent = || "one".parse::<murmur_core::Label>().unwrap();
    for lie in [
        yes(request, vec![one_of(&a)]),
        yes(asked.id, vec![one_of(&a)]),
        Event::PolicySet {
            machine,
            agent: Some(agent()),
            policy: Some(Policy::Auto),
        },
        Event::PolicySet {
            machine,
            agent: None,
            policy: Some(Policy::Auto),
        },
        Event::TeamSet {
            team: "shop".parse().unwrap(),
            by: Author::Human,
            patch: Packed::new(&gone).unwrap(),
        },
        Event::AgentNamed {
            machine,
            agent: agent(),
            name: Some("worse".parse().unwrap()),
        },
        Event::Lead {
            machine: Raw::id_of(&c),
            agent: agent(),
        },
        // The only one that counts: so everything before it has arrived.
        Event::HumanNamed {
            human: Some(murmur_proto::HumanId(Raw::id_of(&c))),
            name: "robert".parse().unwrap(),
        },
    ] {
        liar.claim(lie).await;
    }
    let arrived = |status: &Status| {
        let mut names = status.humans.iter().filter_map(|human| human.name.as_ref());
        names.any(|name| name.as_str() == "robert")
    };
    let after = a.until("the last lie", arrived).await;
    assert_eq!(policies(&after), policies(&before));
    assert_eq!(
        (after.lead, after.teams, after.changes.len()),
        (before.lead, before.teams, 1)
    );
}
