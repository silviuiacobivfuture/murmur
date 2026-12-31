//! What a reviewer has to say before a task is done, and what has to be reviewed before
//! new work begins.

use std::collections::BTreeSet;

use murmur_proto::{
    AgentRef, Author, Check, FlowRules, Held, MAX_TRIED, MIN_TRIED, TaskAct, TaskEntry, TaskState,
    TriedPoint, points,
};

use super::view::View;
use crate::Engine;

/// Of a point beside what was tried, in characters.
const MAX_SHOWN: usize = 200;

/// The same whatever the letters and spaces are.
fn plain(text: &str) -> String {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    words.join(" ").to_lowercase()
}

/// `checked` is what the worker said, which proves nothing.
fn check_tried(
    tried: &[String],
    points: &[String],
    checked: &str,
    is_for_each: bool,
) -> Result<(), Held> {
    let said = tried.iter().filter(|one| !one.trim().is_empty()).count();
    let needed = if is_for_each { points.len() } else { 1 };
    if said < needed || said != tried.len() || (is_for_each && said > needed) {
        let points = needed;
        return Err(Held::NoProof { points, said });
    }
    let poor = |why: String| Err(Held::PoorProof(why));
    let copied: BTreeSet<_> = points.iter().map(|one| plain(one)).collect();
    let mut seen = BTreeSet::new();
    for (place, one) in tried.iter().enumerate() {
        let place = place + 1;
        let length = one.trim().chars().count();
        if length < MIN_TRIED {
            return poor(format!(
                "what you tried for point {place} has {length} characters, not {MIN_TRIED} at least"
            ));
        }
        if length > MAX_TRIED {
            return poor(format!(
                "what you tried for point {place} has {length} characters, not {MAX_TRIED} at most"
            ));
        }
        let words = plain(one);
        if copied.contains(&words) {
            return poor(format!(
                "for point {place} you only repeat the point itself"
            ));
        }
        if words == plain(checked) {
            return poor(format!(
                "for point {place} you only repeat what its worker said"
            ));
        }
        if !seen.insert(words) {
            return poor(format!(
                "you say the same for point {place} as for one before"
            ));
        }
    }
    Ok(())
}

fn short(point: &str) -> String {
    match point.char_indices().nth(MAX_SHOWN) {
        Some((end, _)) => format!("{}…", point[..end].trim_end()),
        None => point.to_owned(),
    }
}

/// Each entry with its point.
pub(super) fn paired(tried: &[String], points: &[String]) -> Vec<TriedPoint> {
    let points = points
        .iter()
        .cloned()
        .chain(std::iter::repeat(String::new()));
    let pair = |(tried, point): (&String, String)| TriedPoint {
        point,
        tried: tried.trim().to_owned(),
    };
    tried.iter().zip(points).map(pair).collect()
}

impl Engine {
    /// Whether only the Human can finish it, whatever a reviewer says.
    pub(super) fn is_for_human(&self, rules: &FlowRules, view: &View<'_>) -> bool {
        rules.has(Check::YouFinish)
            || view.fold.rounds >= rules.most_rounds
            || self.is_yours(view, rules)
    }

    /// Before a reviewer accepts. The Human owes nobody a proof.
    pub(super) fn check_proof(&self, view: &View<'_>, entry: &TaskEntry) -> Result<(), Held> {
        let (Author::Agent(_), false) = (&entry.by, entry.free) else {
            return Ok(());
        };
        let points = points(&view.fold.text);
        let rules = self.rules_of(view);
        match &entry.act {
            TaskAct::Proof { tried, .. } => {
                check_tried(tried, &points, &view.fold.checked, rules.has(Check::Proof))
            }
            TaskAct::Accept { .. } if view.fold.proof().is_empty() => Err(Held::NoProof {
                points: if rules.has(Check::Proof) {
                    points.len()
                } else {
                    1
                },
                said: 0,
            }),
            _ => Ok(()),
        }
    }

    /// Fills in for which points and which text a proof is, as this machine knows them.
    pub(super) fn complete_proof(&self, view: &View<'_>, act: &mut TaskAct) {
        if let TaskAct::Proof {
            tried,
            points: of,
            text,
            ..
        } = act
        {
            let known = points(&view.fold.text);
            *of = match known.len() == tried.len() && known.len() > 1 {
                true => known.iter().map(|one| short(one)).collect(),
                false => Vec::new(),
            };
            *text = Some(view.fold.seen.clone());
        }
    }

    /// The task that this agent has to review before it begins another one. One that it
    /// explained, or that it does not know of yet, holds back nothing.
    pub(super) fn owes_review(&self, agent: &AgentRef, all: &[View<'_>]) -> Option<String> {
        let owed = all.iter().find(|view| {
            let fold = &view.fold;
            let rules = self.rules_of(view);
            view.state == TaskState::Review
                && fold.reviewer.as_ref() == Some(agent)
                && fold.proof().is_empty()
                && fold.waits.is_none()
                && fold.rounds < rules.most_rounds
                && rules.has(Check::Review)
                && !self.needs_yes(fold)
        });
        owed.map(View::key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|one| (*one).to_owned()).collect()
    }

    #[test]
    fn a_lazy_proof_is_none() {
        let points = all(&["A customer can pay by card.", "A receipt comes by e-mail."]);
        let good = [
            "I paid 10 euro with a test card and the order was paid.",
            "I opened the mail box and the receipt was there.",
        ];
        let checked = "I paid with a card and looked at the mail.";
        let code = |tried: &[&str], is_for_each| {
            check_tried(&all(tried), &points, checked, is_for_each).err()
        };
        assert_eq!(code(&good, true), None);
        assert_eq!(code(&good[..1], false), None);
        for tried in [
            &[][..],
            &good[..1],
            &[good[0], " "],
            &[good[0], good[1], "And one more thing that I tried."],
        ] {
            let held = code(tried, true);
            assert!(matches!(held, Some(Held::NoProof { .. })), "{tried:?}");
        }
        for tried in [
            [good[0], "It works."],
            [good[0], good[0]],
            [good[0], "a receipt comes by E-Mail"],
            [good[0], checked],
        ] {
            let held = code(&tried, true);
            assert!(matches!(held, Some(Held::PoorProof(_))), "{tried:?}");
        }
        assert!(code(&["Works"], false).is_some());
    }
}
