//! Why a task does not go on, in the words of the page.

use murmur_proto::{Mark, TaskInfo};

use crate::{icons, text};

/// Why a task does not go on.
pub struct Marked {
    pub mark: Mark,
    pub glyph: &'static str,
    pub word: String,
    pub about: String,
    /// Only the Human can do something about it.
    pub is_yours: bool,
}

pub(super) struct Kind {
    fits: fn(&Mark) -> bool,
    glyph: &'static str,
    pub(super) word: &'static str,
    pub(super) about: &'static str,
    is_yours: bool,
}

const fn kind(
    fits: fn(&Mark) -> bool,
    glyph: &'static str,
    word: &'static str,
    about: &'static str,
    is_yours: bool,
) -> Kind {
    Kind {
        fits,
        glyph,
        word,
        about,
        is_yours,
    }
}

/// By what matters most, as on the page.
pub(super) const MARKS: [Kind; 12] = [
    kind(
        |mark| matches!(mark, Mark::Refused { yours: true, .. }),
        icons::WARNING,
        "Refused by Plane",
        "Try it again, or put this away.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Rewritten),
        icons::BELL_RINGING,
        "Changed after your yes",
        "Somebody else changed this in Plane after you allowed it. No agent goes on with it \
         before you allow it again.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::NeedsFinish),
        icons::BELL_RINGING,
        "Ready for you",
        "The work is done. Only you can finish it now.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Foreign),
        icons::BELL_RINGING,
        "Written by somebody else",
        "Somebody else wrote this in Plane. No agent begins it before you allow it.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::AsksYou),
        icons::BELL_RINGING,
        "Asks you",
        "Its agent asked you something and waits for your answer.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::NeedsYes),
        icons::BELL_RINGING,
        "Needs your yes",
        "The message with this task waits until you allow it.",
        true,
    ),
    kind(
        |mark| matches!(mark, Mark::Error { .. }),
        icons::WARNING,
        "Stopped by an error",
        "Claude stopped with an error. To go on, write to its agent.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Interrupted),
        icons::WARNING,
        "Interrupted",
        "Its agent was interrupted. To go on, write to it.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Silent),
        icons::WARNING,
        "No news",
        "Its agent stopped working and said nothing about this task. Ask it how far it is.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::AgentAway),
        icons::WIFI_SLASH,
        "Agent away",
        "Its agent cannot be reached now. It goes on when that is back.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Waits { .. }),
        icons::CLOCK,
        "Waits",
        "Something else has to happen first.",
        false,
    ),
    kind(
        |mark| matches!(mark, Mark::Refused { .. }),
        icons::WARNING,
        "Refused by Plane",
        "Try it again, or put this away.",
        false,
    ),
];

pub fn marked(task: &TaskInfo) -> Option<Marked> {
    marks(task).into_iter().next()
}

/// The mark of a task that counts most, and all others that only the Human can do
/// something about: none of them may hide another.
pub fn marks(task: &TaskInfo) -> Vec<Marked> {
    let is_rewritten = task.marks.contains(&Mark::Rewritten);
    let mut all = Vec::new();
    let mut left: Vec<_> = task.marks.iter().collect();
    // Whoever changed it is somebody else as well.
    left.retain(|mark| !(is_rewritten && **mark == Mark::Foreign));
    for kind in &MARKS {
        for mark in left.extract_if(.., |mark| (kind.fits)(mark)) {
            if all.is_empty() || kind.is_yours {
                all.push(kind.of(mark));
            }
        }
    }
    all
}

/// What the card about a refusal says. Something else may wait behind it.
pub fn refusal(task: &TaskInfo) -> String {
    let mut all = marks(task).into_iter();
    let mut words = all.next().map_or_else(String::new, |mark| mark.about);
    for more in all.filter(|one| !matches!(one.mark, Mark::Refused { .. })) {
        words += &format!(" It also needs you: {}.", more.word);
    }
    words
}

impl Kind {
    fn of(&self, mark: &Mark) -> Marked {
        let kind = self;
        let (word, more) = match mark {
            Mark::Waits { what } => (format!("Waits: {}", text::one_line(what, 80)), what.trim()),
            Mark::Error { kind: error } => (kind.word.to_owned(), error.trim()),
            _ => (kind.word.to_owned(), ""),
        };
        let about = match mark {
            // It comes as sentences, and what to do follows them.
            Mark::Refused { what, .. } => format!("{} {}", text::clean(what), kind.about),
            _ => format!("{} {}", kind.about, text::clean(more)),
        };
        Marked {
            mark: mark.clone(),
            glyph: kind.glyph,
            word,
            about: about.trim().to_owned(),
            is_yours: kind.is_yours,
        }
    }
}
