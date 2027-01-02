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
        tasks: [("SHOP-1".into(), spent(output)), ("API-2".into(), spent(1))].into(),
    };
    let used = Used::of(vec![
        ("desk".parse().unwrap(), Some(facts("api", 5))),
        ("laptop".parse().unwrap(), Some(facts("web", 7))),
        ("old".parse().unwrap(), None),
    ]);
    assert_eq!(used.room.sum().output, 12);
    assert_eq!(used.agents[0].0.to_string(), "web@laptop");
    assert_eq!(used.tasks[0].0, "SHOP-1");
    assert_eq!(used.tasks[0].1.sum().output, 12);
    assert_eq!(used.projects.len(), 2);
    assert_eq!(used.missing, ["old".parse().unwrap()]);
}
