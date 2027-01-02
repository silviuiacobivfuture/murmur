//! What the Claude Code of an agent has beside its conversation, such as its MCP servers,
//! compiled into the binary. The page loads it once somebody opens it.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/parts/sheet.js"),
    include_str!("../page/parts/servers.js"),
    include_str!("../page/parts/form.js"),
    include_str!("../page/parts/memory.js"),
    include_str!("../page/parts/skills.js"),
    include_str!("../page/parts/start.js"),
);
pub(crate) const STYLE: &str = include_str!("../page/parts/parts.css");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));
pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

#[cfg(test)]
mod tests {
    use murmur_proto::{ClaudeScope, LOGIN_NOTE, McpKind, McpState, SERVERS_NOTE};

    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }

    /// The page has the same words as the other screens.
    #[test]
    fn the_words_are_those_of_the_other_screens() {
        for note in [SERVERS_NOTE, LOGIN_NOTE] {
            assert!(SCRIPT.contains(note), "{note}");
        }
        let scopes = ClaudeScope::ALL.into_iter().chain([ClaudeScope::Other]);
        for scope in scopes {
            let pair = format!(
                "{}: ['{}', '{}']",
                scope.word(),
                scope.title(),
                scope.about()
            );
            assert!(SCRIPT.contains(&pair), "{pair}");
        }
        for state in [
            McpState::Connected,
            McpState::Pending,
            McpState::Failed,
            McpState::NeedsAuth,
            McpState::Disabled,
            McpState::Unapproved,
            McpState::Unknown,
        ] {
            assert!(
                SCRIPT.contains(&format!("'{}'", state.title())),
                "{state:?}"
            );
            assert!(SCRIPT.contains(&format!("'{}'", state.help())), "{state:?}");
        }
        for kind in McpKind::ALL {
            let pair = format!("['{}', '{}']", kind.word(), kind.title());
            assert!(SCRIPT.contains(&pair), "{pair}");
        }
    }
}
