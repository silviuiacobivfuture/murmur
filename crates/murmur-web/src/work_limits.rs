//! Limits, usage and rules that end by themselves, compiled into the binary. The page loads
//! them with the page of a room or an agent, and once one of them waits in the Inbox.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/limits/limits.js"),
    include_str!("../page/limits/used.js"),
    include_str!("../page/limits/rules.js"),
    include_str!("../page/limits/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use murmur_proto::{
        AtLimit, LimitKind, MAX_RULE_MILLIS, MONEY_NOTE, NO_MONEY, Spending, USED_SOURCE,
    };

    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/limits");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }

    /// The page has the same words as the other screens.
    #[test]
    fn the_words_are_those_of_the_other_screens() {
        for note in [MONEY_NOTE, NO_MONEY, USED_SOURCE] {
            assert!(SCRIPT.contains(note), "{note}");
        }
        assert!(SCRIPT.contains(&Spending::default().words()));
        for kind in LimitKind::ALL {
            let at = AtLimit {
                agent: "api".parse().unwrap(),
                limit: kind,
                most: 1,
                used: 1,
                since: 1,
                until: None,
                works: false,
                waits: 0,
            };
            for words in [kind.title(), kind.about(), at.next(), at.once()] {
                assert!(SCRIPT.contains(words), "{words}");
            }
            let most = format!("{}],", kind.most());
            assert!(SCRIPT.contains(&most), "{most}");
        }
        let days = MAX_RULE_MILLIS / 60_000 / 1_440;
        assert!(SCRIPT.contains(&format!("{days} * 1440")));
    }
}
