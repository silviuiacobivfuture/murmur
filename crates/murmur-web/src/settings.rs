//! The tabs of the settings and the search in them, compiled into the binary. The page
//! loads them once somebody opens the settings, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/settings/parts.js"),
    include_str!("../page/settings/list.js"),
    include_str!("../page/settings/tabs.js"),
    include_str!("../page/settings/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 18_000, "{} bytes", SERVED.len());
    }
}
