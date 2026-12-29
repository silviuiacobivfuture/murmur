//! Changes that wait for the Human, on whole daemons: who can say yes, and what does
//! not count as one.

use murmur_client::Client;
use murmur_core::Policy;
use murmur_proto::{
    ApprovalOf, ArrangeAsk, Change, ChangeAsk, ChangeInfo, EntryId, NamedChange, Reply, Request,
    Scope, Sender, Status, TeamAsk, TeamPatch, Waiting,
};

use super::humans::office;
use crate::common::{Machine, all_online, pair};

pub const PIN: &str = "4711";

pub fn auto(machine: &str) -> NamedChange {
    Change::Approval {
        of: ApprovalOf::Machine(machine.parse().unwrap()),
        policy: Some(Policy::Auto),
    }
}

pub fn ask(from: Sender, change: NamedChange) -> Request {
    Request::Change(ChangeAsk::Ask {
        from,
        change,
        why: "To work faster".into(),
    })
}

pub fn answer(id: EntryId, allow: bool, seen: &str) -> Request {
    let seen = seen.into();
    Request::Change(ChangeAsk::Answer { id, allow, seen })
}

pub fn one() -> Sender {
    Sender::Agent("one".parse().unwrap())
}

pub fn waits(reply: Reply) -> ChangeInfo {
    match reply {
        Reply::ChangeWaits { change } => change,
        other => panic!("did not wait: {other:?}"),
    }
}

pub fn seen(change: &ChangeInfo) -> &str {
    &change.outcome.as_ref().unwrap().seen
}

pub fn policies(status: &Status) -> Vec<Policy> {
    let agents = status.machines.iter().flat_map(|machine| &machine.agents);
    agents.map(|agent| agent.policy.policy).collect()
}

async fn code(client: &mut Client, request: Request) -> String {
    client.request(&request).await.unwrap_err().failure().code
}

/// `one` on alpha and `two` on beta, in a room with a PIN.
pub async fn with_pin() -> (Machine, Machine) {
    let (a, b) = pair().await;
    a.enable("sa", "one").await;
    // So that both know who leads.
    b.until("the lead", |status| status.lead.is_some()).await;
    b.enable("sb", "two").await;
    a.set_pin(None, Some(PIN)).await;
    b.until("the PIN", |status| status.pin_set).await;
    let all = |status: &Status| policies(status).len() == 2;
    a.until("two is known", all).await;
    b.until("one is known", all).await;
    (a, b)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_waits_until_the_human_allows_it_on_any_machine() {
    let (a, b) = with_pin().await;
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    assert_eq!(
        (asked.why.as_str(), asked.blocked),
        ("To work faster", None)
    );
    let shown = b.until("the request", |s| !s.changes.is_empty()).await;
    let shown = shown.changes[0].clone();
    assert_eq!(shown.id, asked.id);
    // It is in the inbox of every screen that knows such things.
    let Reply::Inbox { items, .. } = b.ask(Request::Inbox).await.unwrap() else {
        panic!("no inbox");
    };
    assert!(
        items
            .iter()
            .any(|item| matches!(&item.what, Waiting::Change { change } if change.id == asked.id))
    );
    assert_eq!(
        b.code(answer(shown.id, true, seen(&shown))).await,
        "control.locked"
    );
    let mut human = b.unlocked(PIN).await;
    let guess = answer(shown.id, true, "guess");
    assert_eq!(code(&mut human, guess).await, "change.outdated");
    assert_eq!(policies(&a.status().await), [Policy::Ask; 2]);
    let yes = answer(shown.id, true, seen(&shown));
    human.request(&yes).await.unwrap();
    a.until("it counts", |s| policies(s).contains(&Policy::Auto))
        .await;
    assert!(a.status().await.changes.is_empty());
    assert_eq!(code(&mut human, yes).await, "change.answered");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_no_needs_no_pin_and_counts_for_everybody() {
    let (a, b) = with_pin().await;
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    b.until("the request", |s| !s.changes.is_empty()).await;
    b.ask(answer(asked.id, false, "")).await.unwrap();
    a.until("the no", |s| s.changes.is_empty()).await;
    assert_eq!(a.code(ask(one(), auto("alpha"))).await, "change.refused");
    assert_eq!(policies(&a.status().await), [Policy::Ask; 2]);
}

/// Its own machine says so, for whoever still types the old name.
#[tokio::test(flavor = "multi_thread")]
async fn the_human_is_told_who_lost_the_name_of_the_lead() {
    let (a, b) = with_pin().await;
    let mut human = a.unlocked(PIN).await;
    let lead = Request::Arrange(ArrangeAsk::RenameAgent {
        agent: "one@alpha".parse().unwrap(),
        name: Some("lead".parse().unwrap()),
    });
    human.request(&lead).await.unwrap();
    assert!(a.status().await.problems.is_empty());
    let agent = "two@beta".parse().unwrap();
    human.request(&Request::SetLead { agent }).await.unwrap();
    for _ in 0..2 {
        let problems = a.status().await.problems;
        assert_eq!(problems.len(), 1);
        assert_eq!(problems[0].code, "agent.name_freed");
        assert_eq!(problems[0].message, "the agent lead is called one now");
    }
    assert!(b.status().await.problems.is_empty());
}

/// Without a PIN nobody can tell who says yes, so nothing gets looser.
#[tokio::test(flavor = "multi_thread")]
async fn without_a_pin_nothing_gets_looser_and_everything_stricter() {
    let (a, _b) = pair().await;
    a.enable("sa", "one").await;
    let policy = |policy| Request::SetPolicy {
        scope: Scope::Agent("one@alpha".parse().unwrap()),
        policy: Some(policy),
    };
    for looser in [Policy::Auto, Policy::Inbox] {
        assert_eq!(a.code(policy(looser)).await, "change.needs_pin");
    }
    a.ask(policy(Policy::Block)).await.unwrap();
    assert_eq!(policies(&a.status().await), [Policy::Block]);
    a.ask(policy(Policy::Ask)).await.unwrap();
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    assert_eq!(asked.blocked.as_ref().unwrap().code, "change.needs_pin");
    let yes = answer(asked.id, true, seen(&asked));
    assert_eq!(a.code(yes.clone()).await, "change.needs_pin");
    // With the first PIN the same request can be allowed.
    a.set_pin(None, Some(PIN)).await;
    assert_eq!(a.status().await.changes[0].blocked, None);
    assert_eq!(a.code(yes.clone()).await, "control.locked");
    a.unlocked(PIN).await.request(&yes).await.unwrap();
    assert!(a.status().await.changes.is_empty());
}

/// Every line of `rules.txt` that loosens something, as an agent or any program on
/// the machine would try it.
#[tokio::test(flavor = "multi_thread")]
async fn no_program_gets_past_the_guard() {
    let (a, _b) = with_pin().await;
    let team = |name: &str| name.parse::<murmur_core::Label>().unwrap();
    let mut human = a.unlocked(PIN).await;
    for agent in ["one@alpha", "two@beta"] {
        let add = Request::SetTeam {
            team: team("shop"),
            agent: agent.parse().unwrap(),
            member: true,
        };
        human.request(&add).await.unwrap();
    }
    let strict = Request::SetPolicy {
        scope: Scope::Machine("alpha".parse().unwrap()),
        policy: Some(Policy::Block),
    };
    human.request(&strict).await.unwrap();
    let before = a.status().await;
    let agent = || "one@alpha".parse().unwrap();
    let requests = [
        Request::SetPolicy {
            scope: Scope::Agent(agent()),
            policy: Some(Policy::Auto),
        },
        Request::SetLead {
            agent: "two@beta".parse().unwrap(),
        },
        Request::StartLead {
            machine: "alpha".parse().unwrap(),
            folder: None,
        },
        Request::SetTeam {
            team: team("shop"),
            agent: agent(),
            member: false,
        },
        Request::Arrange(ArrangeAsk::RenameRoom {
            name: team("garden"),
        }),
        Request::Arrange(ArrangeAsk::RenameAgent {
            agent: agent(),
            name: Some(team("api")),
        }),
    ];
    for request in requests {
        assert_eq!(
            a.code(request.clone()).await,
            "control.locked",
            "{request:?}"
        );
    }
    let approval = |of| Change::Approval {
        of,
        policy: Some(Policy::Auto),
    };
    for (count, change) in [
        approval(ApprovalOf::Agent(agent())),
        approval(ApprovalOf::Team(team("shop"))),
        Change::Lead {
            agent: "two@beta".parse().unwrap(),
        },
        Change::Leave {
            machine: "beta".parse().unwrap(),
        },
        Change::RenameRoom {
            name: team("garden"),
        },
    ]
    .into_iter()
    .enumerate()
    {
        // Whoever it says it is: only the PIN shows the Human.
        let asked = waits(a.ask(ask(Sender::User, change)).await.unwrap());
        assert_eq!(asked.by, murmur_proto::Author::Somebody);
        assert_eq!(
            a.code(answer(asked.id, true, seen(&asked))).await,
            "control.locked"
        );
        assert_eq!(a.status().await.changes.len(), count + 1);
    }
    let after = a.status().await;
    assert_eq!(policies(&after), policies(&before));
    assert_eq!(
        (after.lead, after.room, after.teams, after.machines.len()),
        (before.lead, before.room, before.teams, 2)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn texts_of_a_team_need_no_yes_and_the_end_of_a_strict_one_does() {
    let (a, b) = with_pin().await;
    let change = |patch| {
        Request::Team(TeamAsk::Change {
            from: one(),
            team: "shop".parse().unwrap(),
            patch,
            why: String::new(),
        })
    };
    let purpose = change(TeamPatch {
        purpose: Some("Sell books".into()),
        ..TeamPatch::default()
    });
    assert_eq!(a.ask(purpose).await.unwrap(), Reply::Done);
    let text = |s: &Status| {
        let settings = s.teams.first().and_then(|team| team.settings.as_ref());
        settings.is_some_and(|settings| settings.purpose.text == "Sell books")
    };
    b.until("the purpose", text).await;
    let member = Change::Member {
        team: "shop".parse().unwrap(),
        agent: "one@alpha".parse().unwrap(),
        member: true,
        settings: Vec::new(),
    };
    assert_eq!(a.ask(ask(one(), member)).await.unwrap(), Reply::Done);
    let strict = Change::Approval {
        of: ApprovalOf::Team("shop".parse().unwrap()),
        policy: Some(Policy::Block),
    };
    let asked = waits(a.ask(ask(one(), strict)).await.unwrap());
    let yes = answer(asked.id, true, seen(&asked));
    a.unlocked(PIN).await.request(&yes).await.unwrap();
    let end = change(TeamPatch {
        deleted: true,
        ..TeamPatch::default()
    });
    waits(a.ask(end).await.unwrap());
    assert_eq!(a.status().await.teams.len(), 1);
}

/// The machine of another Human sees nothing of it, and cannot say yes.
#[tokio::test(flavor = "multi_thread")]
async fn another_human_has_no_say() {
    let (a, _b, c) = office().await;
    a.enable("sa", "one").await;
    let asked = waits(a.ask(ask(one(), auto("alpha"))).await.unwrap());
    let known = |s: &Status| s.machines.iter().any(|m| !m.agents.is_empty());
    c.until("one is known", known).await;
    assert!(c.status().await.changes.is_empty());
    c.set_pin(None, Some(PIN)).await;
    let mut other = c.unlocked(PIN).await;
    let yes = answer(asked.id, true, seen(&asked));
    assert_eq!(code(&mut other, yes).await, "change.unknown");
    for (change, expected) in [
        (auto("alpha"), "human.not_yours"),
        (
            Change::RenameRoom {
                name: "garden".parse().unwrap(),
            },
            "room.not_owner",
        ),
    ] {
        assert_eq!(code(&mut other, ask(Sender::User, change)).await, expected);
    }
    assert_eq!(a.status().await.changes.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_machine_leaves_once_the_human_allowed_it() {
    let (a, b) = with_pin().await;
    let leave = Change::Leave {
        machine: "beta".parse().unwrap(),
    };
    let asked = waits(a.ask(ask(one(), leave)).await.unwrap());
    let yes = answer(asked.id, true, seen(&asked));
    a.unlocked(PIN).await.request(&yes).await.unwrap();
    b.until_left().await;
    a.until("beta is gone", all_online(1)).await;
}
