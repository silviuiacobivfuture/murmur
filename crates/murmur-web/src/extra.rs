//! The list of tasks, the page of one, and that of Plane, compiled into the binary. Few people
//! open them, so the page loads them only then, see `extraView` in
//! `page/views/tasks.js`.

use std::sync::LazyLock;

use crate::assets::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. `task.js` tells the page what there is, so it must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/views/plane.js"),
    include_str!("../page/views/task-list.js"),
    include_str!("../page/views/task.js"),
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
