//! The list of tasks and the page of one, compiled into the binary. Few people open them,
//! so the page loads them only then, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. `task.js` tells the page what there is, so it must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/views/task-proposals.js"),
    include_str!("../page/views/task-list.js"),
    include_str!("../page/views/task-sheet.js"),
    include_str!("../page/views/task-proof.js"),
    include_str!("../page/views/task-time.js"),
    include_str!("../page/views/task.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 48_000, "{} bytes", SERVED.len());
    }
}
