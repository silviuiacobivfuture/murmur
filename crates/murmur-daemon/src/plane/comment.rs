//! What an act says to those who look in Plane, as a comment on its task.

use murmur_proto::{Author, MAX_TASK_NOTE, TaskAct, TaskEntry};

/// Of all points together, in characters.
const MAX_PROOF: usize = 4_000;

/// One line for each point, with a tick. In the words of the reviewer, who writes in the
/// language of the room.
fn proof(tried: &[String], points: &[String]) -> String {
    let points = points.iter().map(String::as_str);
    let points = points.chain(std::iter::repeat(""));
    let lines = tried.iter().zip(points).map(|(tried, point)| match point {
        "" => format!("✓ {}", tried.trim()),
        point => format!("✓ {point}\n{}", tried.trim()),
    });
    lines.collect::<Vec<_>>().join("\n\n")
}

/// What an act says to those who look in Plane, if anything.
pub(super) fn comment(entry: &TaskEntry) -> Option<String> {
    let text = match &entry.act {
        TaskAct::Finish {
            result, checked, ..
        } => format!("{}\n\n{}", result.trim(), checked.trim()),
        TaskAct::GiveBack { missing: text, .. }
        | TaskAct::Comment { text, .. }
        | TaskAct::Wait { what: text, .. }
        | TaskAct::Written { what: text, .. }
        | TaskAct::Stop { why: text, .. }
        | TaskAct::Move { why: text, .. }
        | TaskAct::Cancel { why: text, .. } => text.trim().into(),
        TaskAct::Proof { tried, points, .. } => proof(tried, points),
        TaskAct::Plan { note, .. } => note.trim().into(),
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // Neither the Human nor a machine is named there.
    let text = match &entry.by {
        Author::Agent(agent) => format!("{agent}: {text}"),
        Author::Human | Author::Somebody => text.to_owned(),
    };
    let most = match &entry.act {
        TaskAct::Proof { .. } => MAX_PROOF,
        _ => MAX_TASK_NOTE,
    };
    Some(text.chars().take(most).collect())
}
