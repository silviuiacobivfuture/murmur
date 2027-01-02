#![allow(clippy::unwrap_used)]
use murmur_proto::Tokens;

use super::*;

fn turn(id: &str, output: u64) -> TurnUsed {
    TurnUsed {
        id: id.into(),
        model: "m".into(),
        tokens: Some(Tokens {
            output,
            ..Tokens::default()
        }),
        subagent: false,
    }
}

fn name(name: &str) -> Label {
    name.parse().unwrap()
}

#[test]
fn a_turn_that_is_told_twice_counts_once() {
    let (mut book, api) = (Book::default(), name("api"));
    assert!(book.count(("s", &api), Some("SHOP-1"), &turn("t1", 5), 1));
    assert!(!book.count(("s", &api), Some("SHOP-1"), &turn("t1", 5), 2));
    // The same number in another Claude is another turn.
    assert!(book.count(("other", &name("web")), None, &turn("t1", 7), 3));
    assert_eq!(book.agents["s"].1.sum().output, 5);
    assert_eq!(book.tasks["SHOP-1"].sum().output, 5);
}

#[test]
fn nothing_is_lost_when_agents_leave_and_tasks_get_old() {
    let (mut book, api) = (Book::default(), name("api"));
    let many = MAX_TASKS as u64 + 5;
    for number in 0..many {
        let key = format!("SHOP-{number}");
        let turn = turn(&format!("t{number}"), 1);
        book.count(("s", &api), Some(&key), &turn, number + 1);
    }
    book.tidy(|_| false);
    assert!(book.agents.is_empty());
    assert_eq!(book.gone.sum().output, many);
    assert_eq!(book.tasks.len(), MAX_TASKS + 1);
    assert_eq!(book.tasks["SHOP"].sum().output, 5);
    assert!(!book.tasks.contains_key("SHOP-0"));
}

#[test]
fn only_what_comes_after_the_first_number_is_paid_here() {
    let (mut book, api) = (Book::default(), name("api"));
    let told = |micros| CostTold {
        micros,
        unsure: false,
    };
    let mut pay = |micros, task| {
        book.pay(("s", &api), task, told(micros));
        book.agents["s"].1.cost.unwrap().micros
    };
    assert_eq!(pay(900, None), 0);
    assert_eq!(pay(1_000, Some("SHOP-1")), 100);
    assert_eq!(pay(1_000, Some("SHOP-2")), 100);
    // A new conversation begins at zero.
    assert_eq!(pay(30, Some("SHOP-2")), 130);
    assert_eq!(book.tasks["SHOP-1"].cost.unwrap().micros, 100);
    assert_eq!(book.tasks["SHOP-2"].cost.unwrap().micros, 30);
}

/// The attack: another program speaks for a Claude.
#[test]
fn what_cannot_be_a_turn_is_not_counted() {
    assert_eq!(checked(turn("", 1)), None);
    assert_eq!(checked(turn(&"x".repeat(101), 1)), None);
    assert_eq!(checked(turn("a\nb", 1)), None);
    let huge = checked(turn("t", u64::MAX)).unwrap();
    assert_eq!(huge.tokens, None);
    let mut odd = turn("t", 1);
    odd.model = "\u{1b}[31m".into();
    assert_eq!(checked(odd).unwrap().model, "unknown model");
    let context = ContextUse {
        window: Some(0),
        ..ContextUse::default()
    };
    assert_eq!(checked_context(context).unwrap().window, None);
}
