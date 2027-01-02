//! The model, the effort and the / commands of an agent, compiled into the binary. The page
//! loads them once a chat with an agent is open, see `latePart` in `page/shell.js`.

use std::sync::LazyLock;

use crate::short::{short_style, without_comments};

/// A module like that of `more.rs`. Only `start.js`, which runs it, must be last.
const SCRIPT: &str = concat!(
    include_str!("../page/drive/seats.js"),
    include_str!("../page/drive/commands.js"),
    include_str!("../page/drive/runs.js"),
    include_str!("../page/drive/tune.js"),
    include_str!("../page/drive/gauges.js"),
    include_str!("../page/drive/usage.js"),
    include_str!("../page/drive/start.js"),
);

pub(crate) static SERVED: LazyLock<String> = LazyLock::new(|| without_comments(SCRIPT));

pub(crate) static SERVED_STYLE: LazyLock<String> =
    LazyLock::new(|| short_style(include_str!("../page/drive/drive.css")));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_small() {
        assert!(SERVED.len() < 40_000, "{} bytes", SERVED.len());
    }

    #[test]
    fn every_file_is_served() {
        let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/page/drive");
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|kind| kind == "css") {
                continue;
            }
            let text = std::fs::read_to_string(path).unwrap();
            assert!(SCRIPT.contains(&text));
        }
    }

    /// The page has the same words as the other screens.
    #[test]
    fn the_notes_are_those_of_the_other_screens() {
        use murmur_proto::{
            AccountKind, FOOTER_NOTE, MODEL_NOTE, MODELS, NEARLY, NO_WINDOW, NoPlan, OLD_PLAN_NOTE,
            PLAN_NOTE, PLAN_WINDOWS, ROUTER_NOTE, WindowNow,
        };
        for note in [MODEL_NOTE, FOOTER_NOTE, ROUTER_NOTE] {
            assert!(SCRIPT.contains(note), "{note}");
        }
        for note in [
            PLAN_NOTE,
            OLD_PLAN_NOTE,
            NO_WINDOW,
            &WindowNow::Over.words(|_| String::new()),
        ] {
            assert!(SCRIPT.contains(note), "{note}");
        }
        for why in [
            NoPlan::Waits,
            NoPlan::NoPlan,
            NoPlan::NobodyIn,
            NoPlan::TooOld,
            NoPlan::Away,
        ] {
            let pair = format!("['{}', '{}']", why.short(), why.words());
            assert!(SCRIPT.contains(&pair), "{pair}");
        }
        for (kind, name) in PLAN_WINDOWS {
            assert!(SCRIPT.contains(&format!("['{kind}', '{name}'")), "{kind}");
        }
        assert!(SCRIPT.contains(&format!("const NEARLY = {NEARLY};")));
        for kind in [
            AccountKind::Plan,
            AccountKind::Key,
            AccountKind::Cloud,
            AccountKind::Nobody,
            AccountKind::Unknown,
        ] {
            assert!(SCRIPT.contains(kind.words()), "{}", kind.words());
        }
        for (model, name) in MODELS {
            assert!(SCRIPT.contains(&format!("['{model}', '{name}'")), "{model}");
        }
    }
}
