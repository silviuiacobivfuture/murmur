//! Limits on whole daemons: what stops, what still arrives, and who may change it. And
//! rules that end by themselves.

use murmur_core::Policy;
use murmur_proto::{
    ApprovalOf, Change, CostTold, DriveAsk, Ends, Event, Item, LimitAsk, LimitFacts, LimitKind,
    LimitOf, PlanWindow, Reply, Request, Sender, Status, SubagentAsk, Tokens, Told, TurnUsed, Used,
    Waiting, WorkLimits,
};

use super::{
    changes::{PIN, answer, ask, seen, waits, with_pin},
    commands::{By, done, refused},
};
use crate::common::{Machine, asking::turn, inbox};

/// Types a command and shows the PIN.
const HUMAN: By = By::Human(&["y"], &[PIN]);

fn starts(most: u32) -> WorkLimits {
    WorkLimits {
        starts: Some(most),
        ..WorkLimits::default()
    }
}

fn set(of: LimitOf<murmur_core::Address>, limits: WorkLimits) -> Request {
    Request::Limits(LimitAsk::Set { of, limits })
}

async fn by_human(machine: &Machine, request: Request) -> Reply {
    let mut client = machine.unlocked(PIN).await;
    client.request(&request).await.unwrap()
}

fn facts(status: &Status, agent: &str) -> Option<LimitFacts> {
    let all = status.machines.iter().filter_map(|one| one.facts.as_ref());
    let mut all = all.flat_map(|facts| &facts.limits);
    let found = all.find(|(name, _)| name.as_str() == agent);
    found.map(|(_, facts)| facts.clone())
}

fn stopped(agent: &str) -> impl Fn(&Status) -> bool {
    move |status| facts(status, agent).is_some_and(|facts| facts.reached.is_some())
}

fn goes(agent: &str) -> impl Fn(&Status) -> bool {
    move |status| facts(status, agent).is_none_or(|facts| facts.reached.is_none())
}

fn send(from: Sender, to: &str, text: &str) -> Request {
    Request::Send {
        from,
        to: to.parse().unwrap(),
        text: text.into(),
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    }
}

fn texts(items: &[Item]) -> Vec<&str> {
    let words = items.iter().filter_map(|item| match &item.event {
        Event::Message(message) => Some(message.text.as_str()),
        _ => None,
    });
    words.collect()
}

async fn starts_subagent(machine: &Machine, id: &str) {
    let take = SubagentAsk::Take {
        claude_session: "sb".into(),
        id: id.into(),
        kind: "Explore".into(),
    };
    let mut hook = machine.client().await;
    hook.take(&Request::Subagents(take)).await.unwrap();
    hook.received().await;
    machine.status().await;
}

fn tell(told: Told) -> Request {
    Request::Drive(DriveAsk::Tell {
        claude_session: "sb".into(),
        told,
    })
}

fn plan(percent: u32) -> Request {
    tell(Told {
        plan: Some(vec![PlanWindow {
            kind: "five_hour".into(),
            percent,
            resets: None,
        }]),
        ..Told::default()
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_at_its_limit_gets_only_what_the_human_writes() {
    let (a, b) = with_pin().await;
    let auto = Change::Approval {
        of: ApprovalOf::Machine("beta".parse().unwrap()),
        policy: Some(Policy::Auto),
    };
    let asked = waits(a.ask(ask(Sender::User, auto)).await.unwrap());
    by_human(&a, answer(asked.id, true, seen(&asked))).await;
    by_human(&a, set(LimitOf::Room, starts(1))).await;
    b.until("the limit", |s| !s.settings.limits.is_empty())
        .await;

    b.ask(turn("sb", true)).await.unwrap();
    starts_subagent(&b, "x1").await;
    let status = a.until("two stops", stopped("two")).await;
    let reached = facts(&status, "two").unwrap().reached.unwrap();
    assert_eq!((reached.limit, reached.most), (LimitKind::Starts, 1));
    assert!(reached.works, "its turn goes on");
    b.ask(turn("sb", false)).await.unwrap();

    let one = Sender::Agent("one".parse().unwrap());
    a.ask(send(one, "two@beta", "more work")).await.unwrap();
    let waits = |s: &Status| {
        let reached = facts(s, "two").and_then(|facts| facts.reached);
        reached.is_some_and(|reached| reached.waits == 1)
    };
    // It looks, and its message stays where it is.
    for _ in 0..50 {
        let items = b.receive("sb").await;
        // What murmur says about the limit arrives.
        assert!(!texts(&items).contains(&"more work"), "{items:#?}");
        if waits(&b.status().await) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    a.until("its message waits", waits).await;
    // The Human sees it on each machine.
    let is_card = |item: &murmur_proto::InboxItem| matches!(item.what, Waiting::Limit { .. });
    inbox::until(&a, "the card", |items| items.iter().any(is_card)).await;

    by_human(&a, send(Sender::User, "two@beta", "go on")).await;
    for _ in 0..500 {
        if texts(&b.receive("sb").await).contains(&"go on") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    a.until("it goes on", goes("two")).await;
    inbox::until(&a, "no card", |items| !items.iter().any(is_card)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_goes_on_once_and_the_limit_stays() {
    let (a, b) = with_pin().await;
    let usage = WorkLimits {
        five_hour: Some(80),
        ..WorkLimits::default()
    };
    by_human(&a, set(LimitOf::Agent("two@beta".parse().unwrap()), usage)).await;
    b.until("the limit", |s| !s.settings.limits.is_empty())
        .await;
    b.ask(turn("sb", false)).await.unwrap();
    b.ask(plan(79)).await.unwrap();
    let below = |s: &Status| facts(s, "two").is_some_and(|it| it.used.five_hour == Some(79));
    a.until("below it", below).await;
    b.ask(plan(85)).await.unwrap();
    a.until("at it", stopped("two")).await;
    let said = done(&a, By::Agent, "limit").await;
    assert!(said.contains("two@beta stopped."), "{said}");
    done(&a, HUMAN, "limit go-on two@beta").await;
    a.until("it goes on", goes("two")).await;
    b.ask(plan(90)).await.unwrap();
    let more = |s: &Status| facts(s, "two").is_some_and(|it| it.used.five_hour == Some(90));
    let status = a.until("more", more).await;
    assert!(goes("two")(&status));
    let again = Request::Limits(LimitAsk::GoOn {
        agent: "two@beta".parse().unwrap(),
        limit: LimitKind::FiveHour,
    });
    let mut client = a.unlocked(PIN).await;
    let error = client.request(&again).await.unwrap_err();
    assert_eq!(error.failure().code, "limit.not_reached");
}

/// The attack: an agent takes away what holds it back.
#[tokio::test(flavor = "multi_thread")]
async fn only_the_human_sets_a_limit() {
    let (a, b) = with_pin().await;
    by_human(&a, set(LimitOf::Room, starts(1))).await;
    b.until("the limit", |s| !s.settings.limits.is_empty())
        .await;
    for line in [
        "limit set --subagents off",
        "limit clear",
        "limit set two@beta --subagents 9",
        "limit go-on two@beta",
    ] {
        refused(&b, By::Agent, line, "").await;
        refused(&b, By::Program, line, "").await;
    }
    // Without the command line, and without the PIN.
    let off = WorkLimits::default();
    assert_eq!(b.code(set(LimitOf::Room, off)).await, "control.locked");
    // Nor as a request that the Human could overlook.
    let change = Change::Limit {
        of: LimitOf::Room,
        limits: off,
        at: u64::MAX,
    };
    let two = Sender::Agent("two".parse().unwrap());
    assert_eq!(b.code(ask(two, change)).await, "limit.by_hand");
    let change = Change::GoOn {
        agent: "two@beta".parse().unwrap(),
        limit: LimitKind::Starts,
        since: u64::MAX,
    };
    let two = Sender::Agent("two".parse().unwrap());
    assert_eq!(b.code(ask(two, change)).await, "limit.by_hand");
    assert_eq!(a.status().await.settings.limits[0].limits, starts(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_is_no_way_around_a_limit() {
    let (a, mut b) = with_pin().await;
    by_human(&a, set(LimitOf::Room, starts(1))).await;
    b.until("the limit", |s| !s.settings.limits.is_empty())
        .await;
    starts_subagent(&b, "x1").await;
    b.until("two stops", stopped("two")).await;
    b.stop().await;
    b.resume().await;
    b.until("it still stops", stopped("two")).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn each_turn_counts_once_on_all_machines() {
    let (a, b) = with_pin().await;
    let turn = |id: &str, output| TurnUsed {
        id: id.into(),
        model: "m".into(),
        tokens: Some(Tokens {
            output,
            ..Tokens::default()
        }),
        subagent: false,
    };
    let told = |turns, micros| {
        tell(Told {
            turns,
            cost: Some(CostTold {
                micros,
                unsure: false,
            }),
            ..Told::default()
        })
    };
    b.ask(told(vec![turn("t1", 5)], 1_000)).await.unwrap();
    // It did not hear the answer, and says it again.
    let both = vec![turn("t1", 5), turn("t2", 7)];
    b.ask(told(both, 31_000)).await.unwrap();
    let mut last = Used::default();
    for _ in 0..500 {
        let Reply::Used(used) = a.ask(Request::Limits(LimitAsk::Used)).await.unwrap() else {
            panic!("no usage");
        };
        last = used;
        if last.room.sum().output == 12 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(last.room.sum().output, 12);
    assert_eq!(last.room.cost.unwrap().micros, 30_000);
    let of_two = last.agents.iter();
    let mut of_two = of_two.filter(|one| one.agent.to_string() == "two@beta");
    assert_eq!(of_two.next().unwrap().used.turns, 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_rule_ends_by_itself_on_all_machines() {
    let (a, b) = with_pin().await;
    let now = std::time::SystemTime::now();
    let now = now.duration_since(std::time::UNIX_EPOCH).unwrap();
    let at = u64::try_from(now.as_millis()).unwrap() + 3_000;
    let timed = |ends| Change::Timed {
        of: ApprovalOf::Room,
        policy: Policy::Auto,
        ends,
        before: None,
    };
    let past = ask(Sender::User, timed(Ends::At { at: 5 }));
    assert_eq!(a.code(past).await, "rule.end");
    let asked = a.ask(ask(Sender::User, timed(Ends::At { at }))).await;
    let asked = waits(asked.unwrap());
    by_human(&a, answer(asked.id, true, seen(&asked))).await;
    let counts = |s: &Status| s.settings.approval == Some(Policy::Auto);
    b.until("it counts", counts).await;
    for machine in [&a, &b] {
        let is_over = |s: &Status| s.settings.approval.is_none() && s.settings.timed.is_empty();
        machine.until("it ended", is_over).await;
        let is_told = |item: &murmur_proto::InboxItem| matches!(&item.what, Waiting::Rule { notice } if notice.ended.is_some());
        inbox::until(machine, "the word", |items| items.iter().any(is_told)).await;
    }
}
