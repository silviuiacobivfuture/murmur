//! What an agent did, step by step, and its talks, compiled into the binary. The page
//! loads it once somebody opens the work of an agent, see `laterScript` in
//! `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module like that of `more.rs`. `work-track.js` tells the page what there is, so it
/// must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/context/diff.js"),
    include_str!("../page/views/work-change.js"),
    include_str!("../page/views/work-entry.js"),
    include_str!("../page/views/work-chat.js"),
    include_str!("../page/views/work-talks.js"),
    include_str!("../page/views/work-track.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 42_000, "{} bytes", SERVED.len());
    }
}
