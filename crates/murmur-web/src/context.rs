//! The editor for the texts that tell agents how to work, compiled into the binary. The
//! page loads it once somebody opens a text, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::shorten::{without_comments, without_style_comments};

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/context/data.js"),
    include_str!("../page/context/diff.js"),
    include_str!("../page/context/editor.js"),
    include_str!("../page/context/claude.js"),
    include_str!("../page/context/counts.js"),
    include_str!("../page/context/versions.js"),
    include_str!("../page/context/proposals.js"),
    include_str!("../page/context/start.js"),
);
pub(crate) const STYLE: &str = include_str!("../page/context/context.css");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));
pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| without_style_comments(STYLE));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 36_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/context");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text) || STYLE.contains(&text));
        }
    }
}
