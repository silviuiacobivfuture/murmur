#![allow(clippy::unwrap_used)]
use super::*;

fn turn(model: &str, output: u64) -> TurnUsed {
    TurnUsed {
        id: format!("{model}{output}"),
        model: model.into(),
        tokens: Some(Tokens {
            input: 1,
            output,
            cache_read: 10,
            cache_write: 2,
        }),
        subagent: false,
    }
}

#[test]
fn what_nobody_said_is_unknown_and_not_zero() {
    let mut used = Spending::default();
    assert_eq!(used.words(), "Not known. murmur counted no turn yet.");
    let silent = TurnUsed {
        id: "t".into(),
        ..TurnUsed::default()
    };
    used.count(&silent, 7);
    assert!(!used.is_known());
    assert_eq!((used.turns, used.unknown, used.since), (1, 1, 7));
    used.count(&turn("m", 5), 9);
    assert!(used.is_known());
    assert_eq!(
        used.words(),
        "3 read, 5 written, 10 from the cache. 1 turn without a number."
    );
    assert_eq!(used.since, 7);
}

#[test]
fn numbers_are_short_and_never_rounded_up() {
    for (count, words) in [
        (0, "0"),
        (999, "999"),
        (1_000, "1 k"),
        (1_290, "1.2 k"),
        (12_900, "12 k"),
        (999_999, "999 k"),
        (1_250_000, "1.2 M"),
        (3_000_000_000, "3 G"),
    ] {
        assert_eq!(short(count), words, "{count}");
    }
}

#[test]
fn a_project_is_the_sum_of_its_tasks_and_a_room_of_its_agents() {
    let spent = |output| {
        let mut spending = Spending::default();
        spending.count(&turn("m", output), 5);
        spending
    };
    let facts = |agent: &str, output| UsedFacts {
        agents: [(agent.parse().unwrap(), spent(output))].into(),
        gone: Spending::default(),
        tasks: [
            ("SHOP-1".into(), spent(output)),
            ("API-2".into(), spent(1)),
            // Of tasks that are long over.
            ("API".into(), spent(100)),
        ]
        .into(),
        context: BTreeMap::new(),
        ..UsedFacts::default()
    };
    let used = Used::of(vec![
        ("desk".parse().unwrap(), Some(facts("api", 5))),
        ("laptop".parse().unwrap(), Some(facts("web", 7))),
        ("old".parse().unwrap(), None),
    ]);
    assert_eq!(used.room.sum().output, 12);
    assert_eq!(used.agents[0].agent.to_string(), "web@laptop");
    assert_eq!(used.tasks[0].0, "SHOP-1");
    assert_eq!(used.tasks[0].1.sum().output, 12);
    assert_eq!(used.tasks.len(), 2);
    assert_eq!(used.projects.len(), 2);
    assert_eq!(used.projects[0].1.sum().output, 202);
    assert_eq!(used.missing, ["old".parse().unwrap()]);
}

#[test]
fn the_context_is_full_only_as_far_as_claude_code_said_it() {
    let mut context = ContextUse::default();
    assert_eq!(context.percent(), None);
    assert!(context.words().starts_with("Not known"));
    context.tokens = Tokens {
        input: 20_000,
        cache_read: 90_000,
        cache_write: 10_000,
        output: 0,
    };
    assert_eq!(context.words(), "120 k. How much fits is not known.");
    context.window = Some(200_000);
    assert_eq!(context.words(), "120 k of 200 k, 60 percent");
    context.window = Some(0);
    assert_eq!(context.percent(), None);
}

#[test]
fn money_is_always_called_an_estimate() {
    let mut used = Spending::default();
    assert_eq!(used.cost_words(), NO_MONEY);
    for (micros, unsure) in [(1_200_000, false), (30_000, true)] {
        used.pay(CostTold { micros, unsure });
    }
    assert_eq!(
        used.cost_words(),
        "Estimate of Claude Code: about $1.23. One of its models has no known price."
    );
    assert_eq!(dollars(9), "less than $0.01");
    assert_eq!(dollars(0), "about $0.00");
}
