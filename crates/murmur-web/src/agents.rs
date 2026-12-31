//! Starting agents, and their subagents, compiled into the binary. The page loads them
//! once somebody needs them, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::assets::without_comments;

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/overlays/permit.js"),
    include_str!("../page/agents/overview.js"),
    include_str!("../page/agents/begin.js"),
    include_str!("../page/agents/allow.js"),
    include_str!("../page/agents/starts.js"),
    include_str!("../page/agents/subagents.js"),
    include_str!("../page/agents/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 50_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/agents");
        for entry in std::fs::read_dir(folder).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }
}
