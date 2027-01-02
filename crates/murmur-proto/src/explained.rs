//! What `murmur explain` says about the code of an error, for the window and the page. The
//! entries belong to the command line, which neither of them uses. So the program shows
//! them the way there when it starts.

use std::sync::OnceLock;

use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Explained {
    pub code: &'static str,
    pub meaning: &'static str,
    /// The first step is the most likely to help.
    pub steps: &'static [&'static str],
}

type Find = fn(&str) -> Option<Explained>;

static FIND: OnceLock<Find> = OnceLock::new();

/// Once, at the start of the program. Later ones change nothing.
pub fn explain_with(find: Find) {
    let _ = FIND.set(find);
}

/// `None` if nothing more is known than the error says itself.
pub fn explained(code: &str) -> Option<Explained> {
    FIND.get().and_then(|find| find(code))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_explained_only_once_there_is_a_way_to_it() {
        assert_eq!(explained("a.b"), None);
        let one = |code: &str| {
            (code == "a.b").then_some(Explained {
                code: "a.b",
                meaning: "It means this.",
                steps: &["Do that."],
            })
        };
        explain_with(one);
        explain_with(|_| None);
        assert_eq!(
            explained("a.b").map(|found| found.steps),
            Some(&["Do that."][..])
        );
        assert_eq!(explained("a.c"), None);
    }
}
