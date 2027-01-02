//! What a task says: its text, how one text is told from another, and what is
//! left of what somebody said about it.

use murmur_core::Address;
use murmur_proto::{
    AgentRef, COMMENTED, DONE_WHEN, GateSet, NOT_PART, Priority, TaskAct, TaskDraft,
};

/// A task's text, as it is shown and as Plane gets it.
pub fn task_text(draft: &TaskDraft) -> String {
    let parts = [
        ("", &draft.why),
        (DONE_WHEN, &draft.done_when),
        (NOT_PART, &draft.not),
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
        TaskAct::Comment { text, .. } => text,
        TaskAct::Plan { note, .. } => note,
        TaskAct::Written { what, .. } => what,
        TaskAct::Ran {
            command, commit, ..
        } => return format!("{} on {}", command.trim(), short_commit(commit)),
        TaskAct::Risk { risk, .. } => risk.words(),
        _ => "",
    }
    .trim()
    .to_owned()
}

/// What steps did that change where the time of a task goes.
pub(super) const WRITTEN: &str = "Written, not tested";
pub(super) const PROVEN: &str = "Reviewed";
pub(super) const ALLOWED: &str = "Allowed";
pub(super) const WAITS: &str = "Waits";
pub(super) const GOES_ON: &str = "Goes on";

fn short_commit(commit: &str) -> String {
    commit.chars().take(10).collect()
}

/// What a step did, where its state does not say it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Did {
    /// The state says it.
    Moved,
    Given(AgentRef),
    ToReviewer(AgentRef),
    Other(&'static str),
}

impl Did {
    pub(super) fn of(act: &TaskAct) -> Self {
        match act {
            TaskAct::Give { to, .. } => Self::Given(to.clone()),
            TaskAct::Review { by, .. } => Self::ToReviewer(by.clone()),
            TaskAct::Edit { .. } => Self::Other("Written again"),
            TaskAct::Proof { .. } => Self::Other(PROVEN),
            TaskAct::Allow { .. } => Self::Other(ALLOWED),
            TaskAct::Written { .. } => Self::Other(WRITTEN),
            TaskAct::Ran { passed: true, .. } => Self::Other("A check passed"),
            TaskAct::Ran { .. } => Self::Other("A check failed"),
            TaskAct::Time { .. } => Self::Other("Set its time"),
            TaskAct::Priority { priority, .. } => Self::Other(match priority {
                Priority::Urgent => "Made urgent",
                Priority::High => "Priority: high",
                Priority::Medium => "Priority: medium",
                Priority::Low => "Priority: low",
                Priority::None => "Took the priority away",
            }),
            TaskAct::Gate { set, .. } => Self::Other(match set {
                Some(GateSet::On) => "Turned a check on for it",
                Some(GateSet::Off) => "Turned a check off for it",
                Some(GateSet::Once) => "Let it pass a check once",
                None => "Its checks are as in its project",
            }),
            TaskAct::Plan { goal: true, .. } => Self::Other("Made a goal"),
            TaskAct::Plan { .. } => Self::Other("Planned"),
            TaskAct::Risk { .. } => Self::Other("Looked at what can go wrong"),
            TaskAct::Checked {
                passed: Some(_), ..
            } => Self::Other("The checks passed"),
            TaskAct::Checked { .. } => Self::Other("murmur could not see the checks"),
            TaskAct::Unclear { .. } => Self::Other("Not clear"),
            TaskAct::Comment { .. } => Self::Other(COMMENTED),
            TaskAct::Wait { what, .. } if what.trim().is_empty() => Self::Other(GOES_ON),
            TaskAct::Wait { .. } => Self::Other(WAITS),
            _ => Self::Moved,
        }
    }

    /// In words, with the names that agents have now.
    pub(super) fn words(&self, address: impl Fn(&AgentRef) -> Option<Address>) -> String {
        let name = |agent| {
            let known = address(agent).map(|agent| agent.to_string());
            known.unwrap_or_else(|| "an agent that left".into())
        };
        match self {
            Self::Moved => String::new(),
            Self::Given(agent) => format!("Given to {}", name(agent)),
            Self::ToReviewer(agent) => format!("Given to {} for review", name(agent)),
            Self::Other(words) => (*words).into(),
        }
    }
}
