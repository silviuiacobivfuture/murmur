//! The list of rooms, making and joining one, and messages without an address, compiled into the binary. The page loads
//! them once one of them is opened, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `start.js`, which runs it, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/more/rooms.js"),
    include_str!("../page/more/defaults.js"),
    include_str!("../page/more/members.js"),
    include_str!("../page/more/guide.js"),
    include_str!("../page/more/route.js"),
    include_str!("../page/more/settings.js"),
    include_str!("../page/more/router.js"),
    include_str!("../page/more/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    /// Apart from the limit of the page, since only those who open it load it.
    #[test]
    fn the_screens_stay_small() {
        assert!(SERVED.len() < 48_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/more");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }
}
