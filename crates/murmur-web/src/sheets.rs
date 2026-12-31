//! What few people open, and nobody at the start: the settings of the web page with
//! the pairing code and whether a phone can come, and the sheets for an invitation.
//! Compiled into the binary. The page loads them once one of them is opened.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `start.js`, which tells the page what there is, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/sheets/reach.js"),
    include_str!("../page/sheets/mobile.js"),
    include_str!("../page/sheets/pair.js"),
    include_str!("../page/sheets/invite.js"),
    include_str!("../page/sheets/accept.js"),
    include_str!("../page/sheets/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    /// Apart from the limit of the page, since only those who open it load it.
    #[test]
    fn the_sheets_stay_small() {
        assert!(SERVED.len() < 16_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/sheets");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }
}
