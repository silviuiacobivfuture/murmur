//! Connecting Plane, compiled into the binary. The page loads it only when somebody opens
//! it, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page has.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/views/plane-accounts.js"),
    include_str!("../page/views/plane.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 26_000, "{} bytes", SERVED.len());
    }
}
