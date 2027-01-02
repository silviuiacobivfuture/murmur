#![allow(clippy::unwrap_used)]
use super::*;

fn every() -> Vec<Cause> {
    let others = || vec!["desk".parse().unwrap(), "shop".parse().unwrap()];
    let gone = [
        Gone::SwitchedOff,
        Gone::Stopped,
        Gone::HereOffline,
        Gone::OnlyHere { others: others() },
        Gone::NoMurmur,
        Gone::Crashes { times: 4 },
        Gone::MemoryFull,
        Gone::DiskFull,
        Gone::TooHot,
        Gone::BatteryEmpty,
        Gone::Together { others: others() },
        Gone::Unknown,
        Gone::Theirs,
    ];
    let errors = ["server_error", "max_output_tokens", "model_not_found", ""];
    let mut all: Vec<_> = gone.into_iter().map(Cause::Machine).collect();
    all.extend(errors.map(|kind| Cause::of_error(kind, None)));
    all.extend([
        Cause::Closed,
        Cause::Ended,
        Cause::Limit {
            until: Some("resets 3pm".into()),
        },
        Cause::Limit { until: None },
        Cause::Payment,
        Cause::SignedOut,
        Cause::Interrupted,
        Cause::AsksHuman,
        Cause::Approval {
            human: Some("ann".parse().unwrap()),
        },
        Cause::Approval { human: None },
        Cause::Works,
        Cause::Inbox,
        Cause::Quiet,
    ]);
    all
}

#[test]
fn every_cause_says_what_why_and_what_to_do_in_short_sentences() {
    for cause in every() {
        let words = cause.words(&"laptop".parse().unwrap());
        for text in [&words.what, &words.means, &words.next] {
            assert!(!text.is_empty(), "{cause:?}");
            for sentence in text.split(". ") {
                let count = sentence.split_whitespace().count();
                assert!(count <= 25, "{count} words: {sentence}");
            }
        }
        for text in [&words.means, &words.next] {
            assert!(text.ends_with('.'), "{text}");
        }
    }
}

/// Only what a machine said itself, or what others still see, is said without a doubt.
#[test]
fn a_guess_is_called_probable() {
    for cause in every() {
        let words = cause.words(&"laptop".parse().unwrap());
        let is_guess = match &cause {
            Cause::Machine(gone) => {
                !gone.is_goodbye() && !matches!(gone, Gone::Crashes { .. } | Gone::Theirs)
            }
            Cause::Ended => true,
            _ => false,
        };
        assert_eq!(words.means.contains("robably"), is_guess, "{words:?}");
    }
}

#[test]
fn the_end_of_a_limit_is_only_there_if_claude_code_said_it() {
    let words = |until| Cause::of_error("rate_limit", until).words(&"desk".parse().unwrap());
    assert!(words(Some("resets 3pm")).means.contains("\"resets 3pm\""));
    assert!(words(None).means.contains("did not say until when"));
}

#[test]
fn who_waits_is_one_short_sentence() {
    let agent = "api@desk".parse().unwrap();
    let mut one = NoAnswer::new(agent, Cause::Closed, 5);
    assert_eq!(one.waiting(), "");
    one.waits = vec![YOU.into()];
    assert_eq!(one.waiting(), "Messages wait for it from you.");
    one.waits = ["you", "a@b", "c@d", "e@f", "g@h"].map(String::from).into();
    assert_eq!(
        one.waiting(),
        "Messages wait for it from you, a@b, c@d and 2 more."
    );
}

#[test]
fn causes_keep_their_json() {
    for cause in every() {
        let json = serde_json::to_string(&cause).unwrap();
        assert_eq!(serde_json::from_str::<Cause>(&json).unwrap(), cause);
    }
    let limit = serde_json::to_string(&Cause::Limit { until: None }).unwrap();
    assert_eq!(limit, r#"{"limit":{"until":null}}"#);
}
