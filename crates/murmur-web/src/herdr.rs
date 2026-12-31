//! The page's other layout, compiled into the binary. The page loads it only
//! once it is opened, see `page/layout.js`.

use std::sync::LazyLock;

use crate::shorten::{without_comments, without_style_comments};

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `start.js`, which runs it, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/herdr/kit.js"),
    include_str!("../page/herdr/tree.js"),
    include_str!("../page/herdr/spaces.js"),
    include_str!("../page/herdr/states.js"),
    include_str!("../page/herdr/feeds.js"),
    include_str!("../page/herdr/pane.js"),
    include_str!("../page/herdr/frame.js"),
    include_str!("../page/herdr/actions.js"),
    include_str!("../page/herdr/keys.js"),
    include_str!("../page/herdr/menus.js"),
    include_str!("../page/herdr/dialogs.js"),
    include_str!("../page/herdr/goto.js"),
    include_str!("../page/herdr/mouse.js"),
    include_str!("../page/herdr/start.js"),
);
const STYLE: &str = concat!(
    include_str!("../page/herdr/frame.css"),
    include_str!("../page/herdr/pane.css"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));
pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| {
    let style = without_style_comments(STYLE).replace('\n', "");
    // Around these signs a space means nothing.
    [
        (" {", "{"),
        ("{ ", "{"),
        (" }", "}"),
        (": ", ":"),
        ("; ", ";"),
        (", ", ","),
        (" > ", ">"),
        (";}", "}"),
    ]
    .iter()
    .fold(style, |style, (long, short)| style.replace(long, short))
});

#[cfg(test)]
mod tests {
    use super::*;

    /// It has a limit of its own, since only those who open it load it. 60 KB were
    /// planned for it; compressed, as browsers get it, it is a third of this.
    #[test]
    fn the_layout_stays_small() {
        let size = SERVED.len() + SERVED_STYLE.len();
        assert!(size < 72_000, "{size} bytes");
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/herdr");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                SCRIPT.contains(&text) || STYLE.contains(&text),
                "{}",
                path.display()
            );
        }
    }
}
