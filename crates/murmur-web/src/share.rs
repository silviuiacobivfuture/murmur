//! Rooms shared with another person: the people of a room, giving and ending access, and the
//! rooms of others, compiled into the binary. The page loads them once something is shared,
//! or once somebody opens the people of a room, see `sharedPart` in `page/share.js`.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/share/words.js"),
    include_str!("../page/share/rooms.js"),
    include_str!("../page/share/ask.js"),
    include_str!("../page/share/cards.js"),
    include_str!("../page/share/guest.js"),
    include_str!("../page/share/places.js"),
    include_str!("../page/share/owner.js"),
    include_str!("../page/share/name.js"),
    include_str!("../page/share/people.js"),
    include_str!("../page/share/give.js"),
    include_str!("../page/share/wishes.js"),
    include_str!("../page/share/lend.js"),
    include_str!("../page/share/around.js"),
    include_str!("../page/share/near.js"),
    include_str!("../page/share/start.js"),
);
pub(crate) const STYLE: &str = include_str!("../page/share/share.css");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 110_000, "{} bytes", SERVED.len());
        assert!(SERVED_STYLE.len() < 5_000, "{} bytes", SERVED_STYLE.len());
    }
}
