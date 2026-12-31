//! The points of a task, and what its reviewer says about each.

use serde::{Deserialize, Serialize};

/// Of "done when". A task with more is several tasks.
pub const MOST_POINTS: usize = 5;
/// Of what a reviewer says about one point, in characters.
pub const MIN_TRIED: usize = 20;
pub const MAX_TRIED: usize = 350;
/// Before the points in the text of a task, as murmur writes it.
pub const DONE_WHEN: &str = "Done when: ";
/// Before what is not part of it.
pub const NOT_PART: &str = "Not part of it: ";

/// A list with more lines is a long text, and no list of points.
const MOST_LISTED: usize = 12;

/// One point, with what the reviewer did about it and saw. `point` is empty where the
/// whole result was tried in one go.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TriedPoint {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub point: String,
    pub tried: String,
}

/// What shows that the result of a task is real.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProof {
    /// By its reviewer, for the text that it has now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<TriedPoint>,
}

impl TaskProof {
    pub(crate) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// The points of a text, as somebody has to check them. A text without a list has one
/// point, also one that a person wrote in Plane.
pub fn points(text: &str) -> Vec<String> {
    let done = match text.split_once(DONE_WHEN) {
        Some((_, done)) => done.split(NOT_PART).next().unwrap_or(done),
        // Of a whole text only a list says what to check.
        None => text,
    };
    let listed: Vec<_> = done.lines().filter_map(listed).collect();
    match listed.len() {
        1..=MOST_LISTED => listed,
        _ => {
            let words: Vec<_> = done.split_whitespace().collect();
            vec![words.join(" ")]
        }
    }
}

/// The words of a line that begins as in a list.
fn listed(line: &str) -> Option<String> {
    let line = line.trim();
    let mark = |rest: &str| (!rest.trim().is_empty()).then(|| rest.trim().to_owned());
    if let Some(rest) = ["- ", "* ", "• "]
        .iter()
        .find_map(|one| line.strip_prefix(one))
    {
        return mark(rest);
    }
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    let rest = line.get(digits..).filter(|_| (1..=2).contains(&digits))?;
    let rest = rest.strip_prefix(['.', ')'])?;
    mark(rest.strip_prefix(' ')?)
}

/// Points as the text of a task holds them.
pub fn as_done_when(points: &[String]) -> String {
    let points = points.iter().map(|point| point.trim());
    let points: Vec<_> = points.filter(|point| !point.is_empty()).collect();
    match points.as_slice() {
        [only] => (*only).to_owned(),
        several => {
            let lines: Vec<_> = several.iter().map(|one| format!("- {one}")).collect();
            lines.join("\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_the_lines_of_a_list_or_all_of_it() {
        let own = ["You pay by card.".to_owned(), "You get a mail.".into()];
        let text = format!(
            "Many give up.\n\n{DONE_WHEN}{}\n\n{NOT_PART}- Paying later",
            as_done_when(&own)
        );
        assert_eq!(points(&text), own);
        for (text, expected) in [
            (
                "Why.\n\nDone when: It\nworks.\n\nNot part of it: x",
                vec!["It works."],
            ),
            ("Fix the login", vec!["Fix the login"]),
            (
                "Do this:\n1. One\n2) Two\n• Three",
                vec!["One", "Two", "Three"],
            ),
            (
                "In 2024. it was\n12.5 of them",
                vec!["In 2024. it was 12.5 of them"],
            ),
            ("", vec![""]),
        ] {
            assert_eq!(points(text), expected, "{text:?}");
        }
        assert_eq!(as_done_when(&["One".into(), " ".into()]), "One");
    }
}
