//! The machines of a room, and a terminal of one, compiled into the binary. The page loads
//! each once somebody opens it, see `lateView` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module, so that its names stay apart from those of the page. It uses what
/// the page has. Only `page.js`, which tells the page what there is, must be last.
pub(crate) const SCRIPT: &str = concat!(
    include_str!("../page/machine/watch.js"),
    include_str!("../page/machine/wait.js"),
    include_str!("../page/machine/values.js"),
    include_str!("../page/machine/graph.js"),
    include_str!("../page/machine/disk.js"),
    include_str!("../page/machine/ssh.js"),
    include_str!("../page/machine/permit.js"),
    include_str!("../page/machine/afar.js"),
    include_str!("../page/machine/moved.js"),
    include_str!("../page/machine/on-screen.js"),
    include_str!("../page/machine/afar-edit.js"),
    include_str!("../page/views/machines.js"),
    include_str!("../page/machine/leave.js"),
    include_str!("../page/machine/page.js"),
);
/// What a terminal shows is worked out by the page itself: the usual library for it is
/// larger than the whole page, and adds styles that the page forbids.
pub(crate) const TERMINAL: &str = concat!(
    include_str!("../page/terminal/letters.js"),
    include_str!("../page/terminal/screen.js"),
    include_str!("../page/terminal/keys.js"),
    include_str!("../page/terminal/shells.js"),
    include_str!("../page/terminal/view.js"),
);

/// For both, and only needed with them.
pub(crate) const STYLE: &str = include_str!("../page/machine/machine.css");

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));
pub(crate) static SERVED_TERMINAL: LazyLock<String> = LazyLock::new(|| without_comments(TERMINAL));
pub(crate) static SERVED_STYLE: LazyLock<String> = LazyLock::new(|| short_style(STYLE));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 104_000, "{} bytes", SERVED.len());
        let terminal = SERVED_TERMINAL.len();
        assert!(terminal < 45_000, "{terminal} bytes");
        assert!(SERVED_STYLE.len() < 10_000, "{} bytes", SERVED_STYLE.len());
    }
}
