//! The password and the machines of the Human, and which of them serves the page, compiled
//! into the binary. The page loads them once somebody opens the settings, see
//! `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/own/settings.js"),
    include_str!("../page/own/sheets.js"),
    include_str!("../page/own/find.js"),
    include_str!("../page/own/serving.js"),
    include_str!("../page/own/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 20_000, "{} bytes", SERVED.len());
    }
}
