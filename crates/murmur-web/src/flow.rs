//! The way of work of each project, its checks and its goals, compiled into the binary. The
//! page loads them once somebody opens a project, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/flow/read.js"),
    include_str!("../page/flow/words.js"),
    include_str!("../page/flow/way.js"),
    include_str!("../page/flow/stages.js"),
    include_str!("../page/flow/trend.js"),
    include_str!("../page/flow/time.js"),
    include_str!("../page/flow/pace.js"),
    include_str!("../page/flow/checks.js"),
    include_str!("../page/flow/gates.js"),
    include_str!("../page/flow/goals.js"),
    include_str!("../page/flow/move.js"),
    include_str!("../page/flow/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

/// Also for the page of one task.
pub(crate) const STYLE: &str = include_str!("../page/style/flow.css");

pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 58_000, "{} bytes", SERVED.len());
        assert!(SERVED_STYLE.len() < 12_000, "{} bytes", SERVED_STYLE.len());
    }
}
