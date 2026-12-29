//! What a task says: its text, how one text is told from another, and what is
//! left of what somebody said about it.

use murmur_proto::{TaskAct, TaskDraft};

/// A task's text, as it is shown and as Plane gets it.
pub fn task_text(draft: &TaskDraft) -> String {
    let parts = [
        ("", &draft.why),
        ("Done when: ", &draft.done_when),
        ("Not part of it: ", &draft.not),
    ];
    let parts = parts.iter().filter(|(_, text)| !text.trim().is_empty());
    let parts: Vec<_> = parts
        .map(|(head, text)| format!("{head}{}", text.trim()))
        .collect();
    parts.join("\n\n")
}

/// Tells one text of a task from another, as people read it: how lines are broken
/// is no difference, since Plane does that anew.
pub fn text_mark(title: &str, text: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in [title, text] {
        for word in part.split_whitespace() {
            hasher.update(word.as_bytes());
            hasher.update(b" ");
        }
        hasher.update(b"\n");
    }
    let hash = hasher.finalize().to_hex();
    hash[..32].to_owned()
}

/// What a step says. What is only for the worker, or long, is left out.
pub(super) fn note(act: &TaskAct) -> String {
    match act {
        TaskAct::Finish { result, .. } => result,
        TaskAct::GiveBack { missing, .. } => missing,
        TaskAct::Wait { what, .. } | TaskAct::Unclear { what, .. } => what,
        TaskAct::Stop { why, .. } | TaskAct::Move { why, .. } | TaskAct::Cancel { why, .. } => why,
        _ => "",
    }
    .trim()
    .to_owned()
}
