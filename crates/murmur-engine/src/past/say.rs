//! One line of the history, cut to its length.

use murmur_proto::PastKind;

/// Of a title or a question, in characters.
const SHORT: usize = 90;
/// Of a reason.
const NOTE: usize = 400;

pub(super) struct Said {
    pub(super) kind: PastKind,
    pub(super) what: String,
    pub(super) note: String,
}

pub(super) fn said(kind: PastKind, what: impl Into<String>) -> Option<Said> {
    with(kind, what, "")
}

pub(super) fn with(kind: PastKind, what: impl Into<String>, note: &str) -> Option<Said> {
    Some(Said {
        kind,
        what: what.into(),
        note: cut(note.trim(), NOTE),
    })
}

fn cut(text: &str, most: usize) -> String {
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_owned(),
    }
}

/// On one line.
pub(super) fn quoted(text: &str) -> String {
    let words: Vec<_> = text.split_whitespace().collect();
    format!("“{}”", cut(&words.join(" "), SHORT))
}
