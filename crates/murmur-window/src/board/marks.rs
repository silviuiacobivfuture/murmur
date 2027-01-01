//! Why a task does not go on, in the words of the page.

use murmur_proto::{Mark, TaskInfo, TaskPlace};

use crate::{icons, text};

/// Why a task does not go on.
pub struct Marked {
    pub why: Why,
    pub glyph: &'static str,
    pub word: String,
    pub about: String,
    /// Only the Human can do something about it.
    pub is_yours: bool,
}

/// Where a mark comes from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Why {
    /// The daemon says it.
    Mark(Mark),
    /// It is risky, and the Human has not allowed it.
    AsksFirst,
    /// The Human has not answered a question about it.
    Question,
}

pub(super) struct Kind {
    fits: fn(&Why) -> bool,
    glyph: &'static str,
    pub(super) word: &'static str,
    pub(super) about: &'static str,
    is_yours: bool,
}

const fn kind(
    fits: fn(&Why) -> bool,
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
pub(super) const MARKS: [Kind; 14] = [
    kind(
        |why| matches!(why, Why::Mark(Mark::Refused { yours: true, .. })),
        icons::WARNING,
        "Refused by Plane",
        "Try it again, or put this away.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Rewritten)),
        icons::BELL_RINGING,
        "Changed after your yes",
        "Somebody else changed this in Plane after you allowed it. No agent goes on with it \
         before you allow it again.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::NeedsFinish)),
        icons::BELL_RINGING,
        "Ready for you",
        "The work is done. Only you can finish it now.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Foreign)),
        icons::BELL_RINGING,
        "Written by somebody else",
        "Somebody else wrote this in Plane. No agent begins it before you allow it.",
        true,
    ),
    kind(
        |why| matches!(why, Why::AsksFirst),
        icons::HAND_PALM,
        "Risky: needs your yes",
        "Nobody begins it before you allow it.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Question),
        icons::HAND_PALM,
        "Waits for your answer",
        "Nobody begins it before you answer a question about it.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::AsksYou)),
        icons::BELL_RINGING,
        "Asks you",
        "Its agent asked you something and waits for your answer.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::NeedsYes)),
        icons::BELL_RINGING,
        "Needs your yes",
        "The message with this task waits until you allow it.",
        true,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Error { .. })),
        icons::WARNING,
        "Stopped by an error",
        "Claude stopped with an error. To go on, write to its agent.",
        false,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Interrupted)),
        icons::WARNING,
        "Interrupted",
        "Its agent was interrupted. To go on, write to it.",
        false,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Silent)),
        icons::WARNING,
        "No news",
        "Its agent stopped working and said nothing about this task. Ask it how far it is.",
        false,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::AgentAway)),
        icons::WIFI_SLASH,
        "Agent away",
        "Its agent cannot be reached now. It goes on when that is back.",
        false,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Waits { .. })),
        icons::CLOCK,
        "Waits",
        "Something else has to happen first.",
        false,
    ),
    kind(
        |why| matches!(why, Why::Mark(Mark::Refused { .. })),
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
    let has = |mark: &Mark| task.marks.contains(mark);
    let is_rewritten = has(&Mark::Rewritten);
    // Whoever changed it is somebody else as well.
    let marks = task.marks.iter();
    let marks = marks.filter(|mark| !(is_rewritten && **mark == Mark::Foreign));
    let mut left: Vec<_> = marks.cloned().map(Why::Mark).collect();
    if task.place.asks_first && !is_rewritten && !has(&Mark::Foreign) {
        left.push(Why::AsksFirst);
    }
    if !task.place.questions.is_empty() && !has(&Mark::AsksYou) {
        left.push(Why::Question);
    }
    let mut all = Vec::new();
    for kind in &MARKS {
        for why in left.extract_if(.., |why| (kind.fits)(why)) {
            if all.is_empty() || kind.is_yours {
                all.push(kind.of(why, &task.place));
            }
        }
    }
    all
}

/// Why a task asks the Human before and after the work.
pub fn why_risky(place: &TaskPlace) -> String {
    match place.careful {
        Some(risk) => format!("This is risky work: {}.", risk.words()),
        None if place.all_careful => "In this project every task asks you first.".into(),
        None => "This is risky work.".into(),
    }
}

/// What the card about a refusal says. Something else may wait behind it.
pub fn refusal(task: &TaskInfo) -> String {
    let mut all = marks(task).into_iter();
    let mut words = all.next().map_or_else(String::new, |mark| mark.about);
    for more in all.filter(|one| !matches!(one.why, Why::Mark(Mark::Refused { .. }))) {
        words += &format!(" It also needs you: {}.", more.word);
    }
    words
}

impl Kind {
    fn of(&self, why: Why, place: &TaskPlace) -> Marked {
        let kind = self;
        let own = kind.word.to_owned();
        let (word, more) = match &why {
            Why::Mark(Mark::Waits { what }) => (
                format!("Waits: {}", text::plain_line(what, 80)),
                what.trim(),
            ),
            Why::Mark(Mark::Error { kind: error }) => (own, error.trim()),
            _ => (own, ""),
        };
        let about = match &why {
            // It comes as sentences, and what to do follows them.
            Why::Mark(Mark::Refused { what, .. }) => {
                format!("{} {}", text::unmarked(what), kind.about)
            }
            Why::AsksFirst => format!("{} {}", why_risky(place), kind.about),
            _ => format!("{} {}", kind.about, text::unmarked(more)),
        };
        Marked {
            why,
            glyph: kind.glyph,
            word,
            about: about.trim().to_owned(),
            is_yours: kind.is_yours,
        }
    }
}
