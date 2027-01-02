//! The Inbox, compiled into the binary. The page loads it at the start, beside its own
//! script, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/inbox/groups.js"),
    include_str!("../page/kit/versions.js"),
    include_str!("../page/inbox/versions.js"),
    include_str!("../page/inbox/claude.js"),
    include_str!("../page/inbox/answered.js"),
    include_str!("../page/inbox/view.js"),
    include_str!("../page/inbox/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }
}
