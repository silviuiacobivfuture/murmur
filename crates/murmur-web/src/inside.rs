//! The page of one room, and what is set for an agent in it, compiled into the
//! binary. The page loads them once somebody opens one, see `lateView` in
//! `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/room/storage.js"),
    include_str!("../page/room/nets.js"),
    include_str!("../page/room/room.js"),
    include_str!("../page/room/texts.js"),
    include_str!("../page/room/templates.js"),
    include_str!("../page/room/agent.js"),
    include_str!("../page/room/leading.js"),
    include_str!("../page/room/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 48_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/room");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }
}
