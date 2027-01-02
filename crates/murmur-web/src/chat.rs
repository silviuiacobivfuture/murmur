//! What a conversation shows: its messages with their formats, what can be done with one,
//! search and large files, and the clipboard with the transfers. Compiled into the binary. The page loads it
//! once a conversation is open.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/chat/format.js"),
    include_str!("../page/chat/paint.js"),
    include_str!("../page/chat/files.js"),
    include_str!("../page/chat/given.js"),
    include_str!("../page/chat/removed.js"),
    include_str!("../page/chat/menu.js"),
    include_str!("../page/chat/between.js"),
    include_str!("../page/chat/acts.js"),
    include_str!("../page/chat/message.js"),
    include_str!("../page/chat/search.js"),
    include_str!("../page/chat/list.js"),
    include_str!("../page/chat/write.js"),
    include_str!("../page/chat/clipboard.js"),
    include_str!("../page/chat/transfers.js"),
    include_str!("../page/chat/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

pub(crate) static SERVED_STYLE: LazyLock<String> =
    LazyLock::new(|| short_style(include_str!("../page/chat/chat.css")));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 66_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/chat");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|kind| kind == "css") {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }
}
