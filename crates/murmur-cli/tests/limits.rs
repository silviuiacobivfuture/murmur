//! `murmur limit`, `murmur used` and policies that end by themselves.
#![cfg(unix)]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::*;
use murmur_core::MachineId;
use murmur_proto::{
    AgentUsed, ApprovalOf, AtLimit, Change, ChangeAsk, ContextUse, CostTold, Ends, EntryId, Facts,
    LimitAsk, LimitFacts, LimitKind, LimitOf, LimitRow, LimitUse, NamedRule, Reply, Request,
    Spending, Status, Tokens, Used, WorkLimits,
};

fn limits(minutes: Option<u32>, week: Option<u32>) -> WorkLimits {
    WorkLimits {
        minutes,
        week,
        ..WorkLimits::default()
    }
}

fn limited() -> Status {
    let mut status = status();
    status.settings.limits = vec![LimitRow {
        of: LimitOf::Room,
        limits: limits(Some(60), Some(0)),
    }];
    let facts = LimitFacts {
        used: LimitUse {
            minutes: 61,
            ..LimitUse::default()
        },
        reached: Some(AtLimit {
            agent: label("builder"),
            limit: LimitKind::Minutes,
            most: 60,
            used: 61,
            since: NOW,
            until: None,
            works: false,
            waits: 2,
        }),
    };
    let desk = status.machines.iter_mut().find(|one| one.is_this).unwrap();
    desk.facts = Some(Facts {
        limits: [(label("builder"), facts)].into(),
        ..Facts::default()
    });
    status
}

fn asks(world: &World) -> Vec<LimitAsk> {
    let asks = world.changes().into_iter();
    let asks = asks.filter_map(|request| match request {
        Request::Limits(ask) => Some(ask),
        _ => None,
    });
    asks.collect()
}

#[tokio::test]
async fn without_a_limit_it_says_so() {
    let mut world = World::new();
    assert_eq!(world.run(&["limit"], daemon(status(), vec![])).await, 0);
    assert!(world.out.text().starts_with("No limit."));
}

#[tokio::test]
async fn it_shows_what_is_set_and_who_waits() {
    for line in ["limit", "status"] {
        for width in [44, 80] {
            let mut world = World::new();
            world.env.width = Some(width);
            assert_eq!(world.run(&[line], daemon(limited(), vec![])).await, 0);
            let text = world.out.text();
            let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
            assert!(words.contains("builder@desk stopped."), "{line}: {text}");
            assert!(words.contains("murmur limit go-on"), "{line}: {text}");
            for shown in text.lines() {
                assert!(shown.chars().count() <= width, "{line} at {width}: {shown}");
            }
        }
    }
    let mut world = World::new();
    world.run(&["limit"], daemon(limited(), vec![])).await;
    let text = world.out.text();
    for part in [
        "For each agent of this room",
        "Minutes without a word from you: 60",
        "Claude usage in a week, in percent: no limit",
        "builder@desk: 61 minutes of work",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
}

#[tokio::test]
async fn the_human_sets_a_limit_and_keeps_the_others() {
    let api = "builder@desk";
    for (line, of, expected) in [
        (
            "limit set --minutes 30",
            LimitOf::Room,
            limits(Some(30), Some(0)),
        ),
        (
            "limit set --week usual",
            LimitOf::Room,
            limits(Some(60), None),
        ),
        (
            "limit set builder@desk --minutes off",
            LimitOf::Agent(api.parse().unwrap()),
            limits(Some(0), None),
        ),
        (
            "limit set --all-rooms --week 90",
            LimitOf::All,
            limits(None, Some(90)),
        ),
        ("limit clear", LimitOf::Room, limits(None, None)),
    ] {
        let mut world = World::new();
        world.person(&[]);
        let words: Vec<_> = line.split(' ').collect();
        let code = world.run(&words, daemon(limited(), vec![])).await;
        assert_eq!(code, 0, "{line}: {}", world.err.text());
        let limits = expected;
        assert_eq!(asks(&world), [LimitAsk::Set { of, limits }], "{line}");
    }
    for wrong in ["--minutes 0", "--minutes soon", "--agents -1"] {
        let line = format!("limit set {wrong}");
        let words: Vec<_> = line.split(' ').collect();
        assert_eq!(World::new().alone(&words).await, 2, "{wrong}");
    }
}

#[tokio::test]
async fn an_agent_goes_on_once() {
    let mut world = World::new();
    world.person(&[]);
    let line = ["limit", "go-on", "builder@desk"];
    assert_eq!(world.run(&line, daemon(limited(), vec![])).await, 0);
    let expected = LimitAsk::GoOn {
        agent: "builder@desk".parse().unwrap(),
        limit: LimitKind::Minutes,
    };
    assert_eq!(asks(&world), [expected]);
}

/// The attack: an agent types the command.
#[tokio::test]
async fn an_agent_cannot_change_a_limit() {
    for line in [
        "limit set --minutes off",
        "limit clear",
        "limit go-on builder@desk",
    ] {
        let mut world = World::new();
        world.person(&[]);
        world.env.inside_claude = true;
        let words: Vec<_> = line.split(' ').collect();
        let code = world.run(&words, daemon(limited(), vec![])).await;
        assert_ne!(code, 0, "{line}");
        assert!(asks(&world).is_empty(), "{line}");
    }
}

#[tokio::test]
async fn it_shows_tokens_the_context_and_an_estimate() {
    let spent = Spending {
        models: [(
            "m".into(),
            Tokens {
                input: 10,
                output: 1_500,
                cache_read: 0,
                cache_write: 0,
            },
        )]
        .into(),
        turns: 1,
        since: NOW,
        cost: Some(CostTold {
            micros: 1_230_000,
            unsure: false,
        }),
        ..Spending::default()
    };
    let used = Used {
        agents: vec![AgentUsed {
            agent: "builder@desk".parse().unwrap(),
            used: spent.clone(),
            context: Some(ContextUse {
                tokens: Tokens {
                    input: 50_000,
                    ..Tokens::default()
                },
                model: "m".into(),
                window: Some(200_000),
                at: NOW,
            }),
        }],
        tasks: vec![("SHOP-\x1b[31m1".into(), spent.clone())],
        room: spent,
        missing: vec![label("laptop")],
        ..Used::default()
    };
    let mut others = daemon(status(), vec![]);
    let daemon = move |request: &Request| match request {
        Request::Limits(LimitAsk::Used) => Reply::Used(used.clone()),
        other => others(other),
    };
    let mut world = World::new();
    assert_eq!(world.run(&["used"], daemon).await, 0);
    let text = world.out.text();
    for part in [
        "Context: 50 k of 200 k, 25 percent",
        "Estimate of Claude Code: about $1.23.",
        "you do not pay this amount",
        "The numbers of laptop are missing.",
    ] {
        assert!(text.contains(part), "{part} in {text}");
    }
    assert!(!text.contains('\x1b'), "{text}");
}

fn timed(world: &World) -> Vec<Ends> {
    let asks = world.changes().into_iter();
    let asks = asks.filter_map(|request| match request {
        Request::Change(ChangeAsk::Ask {
            change: Change::Timed { ends, .. },
            ..
        }) => Some(ends),
        _ => None,
    });
    asks.collect()
}

#[tokio::test]
async fn a_policy_can_end_by_itself() {
    let task = Ends::Task {
        key: "SHOP-7".into(),
        id: None,
    };
    for (end, expected) in [
        (["--for", "2h"], Ends::After { minutes: 120 }),
        (["--until-task", "shop-7"], task),
    ] {
        let mut world = World::new();
        let line = ["policy", "set", "auto", "builder@desk", end[0], end[1]];
        world.run(&line, careful(status())).await;
        assert_eq!(timed(&world), [expected], "{}", world.err.text());
    }
    let mut world = World::new();
    let line = ["policy", "set", "auto", "@all", "--until", "23:59"];
    world.run(&line, careful(status())).await;
    let [Ends::At { at }] = timed(&world)[..] else {
        panic!("{}", world.err.text());
    };
    assert!(at > NOW && at - NOW <= 86_400_000);
    for wrong in [["--for", "soon"], ["--until", "24:99"], ["--until", ""]] {
        let mut world = World::new();
        let line = ["policy", "set", "auto", "@all", wrong[0], wrong[1]];
        assert_ne!(world.run(&line, careful(status())).await, 0, "{wrong:?}");
        assert!(timed(&world).is_empty());
    }
}

#[tokio::test]
async fn the_list_says_what_ends_by_itself() {
    let mut status = status();
    status.settings.timed = vec![NamedRule {
        id: EntryId {
            author: MachineId([1; 32]),
            sequence: 1,
        },
        of: ApprovalOf::Room,
        policy: murmur_core::Policy::Auto,
        ends: Ends::After { minutes: 120 },
        since: NOW,
        at: Some(NOW + 7_200_000),
    }];
    let mut world = World::new();
    assert_eq!(world.run(&["policy"], daemon(status, vec![])).await, 0);
    let text = world.out.text();
    assert!(text.contains("These end by themselves"), "{text}");
}
