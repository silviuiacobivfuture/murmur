//! The live map of a room and moving agents, compiled into the binary. The page loads them
//! once Rooms is drawn or somebody takes an agent, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/map/layout.js"),
    include_str!("../page/map/facts.js"),
    include_str!("../page/map/map.js"),
    include_str!("../page/map/further.js"),
    include_str!("../page/map/move.js"),
    include_str!("../page/map/drag.js"),
    include_str!("../page/map/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

/// Only this script needs it, and loads it itself.
pub(crate) const STYLE: &str = include_str!("../page/style/map.css");

pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }
}
