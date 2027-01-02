//! Search over everything and the history of what was decided, compiled into the binary. The
//! page loads them once somebody looks for something, see `laterScript` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::without_comments;

/// A module, so that its names stay apart from those of the page. It uses what the page
/// has. Only `start.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/seek/rooms.js"),
    include_str!("../page/seek/find.js"),
    include_str!("../page/seek/past.js"),
    include_str!("../page/seek/guide.js"),
    include_str!("../page/seek/words.js"),
    include_str!("../page/seek/help.js"),
    include_str!("../page/seek/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_mean_the_same_as_in_the_program() {
        for (name, about) in murmur_proto::CONCEPTS {
            let line = format!("  ['{name}', '{about}'],\n");
            assert!(SCRIPT.contains(&line), "{name}");
        }
    }

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 24_000, "{} bytes", SERVED.len());
    }
}
