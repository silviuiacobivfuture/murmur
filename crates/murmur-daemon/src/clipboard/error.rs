//! What can go wrong with the shared clipboard.

use std::fmt;

use murmur_core::{Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardError {
    NothingShared,
    /// The connection to this machine was lost, or there was none.
    Interrupted(Label),
    /// The machine where it was copied no longer has it.
    Gone(Label),
    AlreadyPasting,
    /// A newer paste took its place.
    Replaced,
    NothingToContinue,
    /// It was removed meanwhile, or something else was copied.
    NoPart,
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NothingShared => f.write_str("nothing has been shared yet"),
            Self::Interrupted(from) => write!(f, "the paste from {from} was interrupted"),
            Self::Gone(from) => write!(f, "{from} no longer has what was copied"),
            Self::AlreadyPasting => f.write_str("this is being pasted already"),
            Self::Replaced => f.write_str("a newer paste replaced this one"),
            Self::NothingToContinue => f.write_str("no paste was interrupted"),
            Self::NoPart => f.write_str("this is not on the shared clipboard any more"),
        }
    }
}

impl std::error::Error for ClipboardError {}

impl Diagnostic for ClipboardError {
    fn code(&self) -> &'static str {
        match self {
            Self::NothingShared => "clipboard.nothing_shared",
            Self::Interrupted(_) => "clipboard.interrupted",
            Self::Gone(_) => "clipboard.gone",
            Self::AlreadyPasting => "clipboard.busy",
            Self::Replaced => "clipboard.replaced",
            Self::NothingToContinue => "clipboard.nothing_to_continue",
            Self::NoPart => "clipboard.no_part",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NothingShared => "nothing was copied, or you cleared the clipboard".into(),
            Self::Interrupted(from) => {
                format!("{from} is offline or the connection broke; what has arrived is kept")
            }
            Self::Gone(_) => "murmur keeps copies for a limited time, and this one is gone".into(),
            Self::AlreadyPasting => "large files take a while to arrive".into(),
            Self::Replaced => "only one paste goes on at a time".into(),
            Self::NothingToContinue => "it has ended, or you gave it up".into(),
            Self::NoPart => "it was removed, or something else was copied since".into(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NothingShared => {
                "copy something, then run `murmur copy` on any of your machines".into()
            }
            Self::Interrupted(from) => format!(
                "nothing to do now; murmur asks you whether to continue once {from} is back"
            ),
            Self::Gone(from) => format!("copy it again on {from}"),
            Self::AlreadyPasting => "wait for it; `murmur status` shows how far it is".into(),
            Self::Replaced => "nothing to do".into(),
            Self::NothingToContinue => "run `murmur paste` for what was copied last".into(),
            Self::NoPart => "run `murmur clip` to see what is there now".into(),
        }
    }
}
