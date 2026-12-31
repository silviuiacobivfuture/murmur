//! The machines of a room, compiled into the binary. The page loads them once somebody
//! opens them, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::shorten::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `machines.js`, which tells the page what there is, must be
/// last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/machine/permit.js"),
    include_str!("../page/views/machines.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 24_000, "{} bytes", SERVED.len());
    }
}
