#![allow(clippy::unwrap_used)]
use super::*;

fn limits(minutes: Option<u32>, starts: Option<u32>) -> WorkLimits {
    WorkLimits {
        minutes,
        starts,
        ..WorkLimits::default()
    }
}

#[test]
fn the_nearest_place_counts_and_zero_is_no_limit() {
    let places = [
        (LimitOf::All, limits(Some(60), Some(5))),
        (LimitOf::Room, limits(Some(30), None)),
        (LimitOf::Agent("api"), limits(Some(0), None)),
    ];
    let found = |agent| {
        let found = counting(&places, &agent).into_iter();
        found
            .map(|one| (one.kind, one.most, one.of))
            .collect::<Vec<_>>()
    };
    assert_eq!(found("api"), [(LimitKind::Starts, 5, LimitOf::All)]);
    assert_eq!(
        found("web"),
        [
            (LimitKind::Minutes, 30, LimitOf::Room),
            (LimitKind::Starts, 5, LimitOf::All)
        ]
    );
    assert!(counting::<&str>(&[], &"api").is_empty());
}

#[test]
fn a_limit_has_to_limit_something() {
    assert_eq!(limits(Some(60), Some(0)).check(true), Ok(()));
    let usage = WorkLimits {
        week: Some(101),
        ..WorkLimits::default()
    };
    assert_eq!(
        usage.check(false),
        Err(LimitRefused::Number(LimitKind::Week))
    );
    let many = WorkLimits {
        at_once: Some(3),
        ..WorkLimits::default()
    };
    assert_eq!(many.check(false), Ok(()));
    assert_eq!(many.check(true), Err(LimitRefused::OfOneAgent));
}

#[test]
fn each_kind_has_a_word_and_says_what_to_do() {
    for limit in LimitKind::ALL {
        assert_eq!(LimitKind::from_word(limit.word()), Some(limit));
        let reached = AtLimit {
            agent: "api".parse().unwrap(),
            limit,
            most: 3,
            used: 3,
            since: 1,
            until: None,
            works: false,
            waits: 0,
        };
        for text in [
            reached.what("api@desk"),
            reached.next().into(),
            reached.once().into(),
            limit.about().into(),
        ] {
            let sentences = text.split(". ").map(|one| one.split_whitespace().count());
            assert!(sentences.max().unwrap() <= 25, "{text}");
        }
    }
}
