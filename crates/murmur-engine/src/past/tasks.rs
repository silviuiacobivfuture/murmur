//! What was done to tasks.

use murmur_proto::{GateSet, Judged, PastKind, TaskAct, TaskEntry, TaskState};

use super::say::{Said, quoted, said, with};
use crate::Engine;

impl Engine {
    /// What murmur only notes for itself is left out.
    pub(super) fn said_of_task(&self, entry: &TaskEntry, title: &str) -> Option<Said> {
        use PastKind::{Decision, Task};
        let task = quoted(title);
        match &entry.act {
            TaskAct::New { .. } => said(Task, format!("wrote {task}")),
            TaskAct::Edit { .. } => said(Task, format!("changed the text of {task}")),
            TaskAct::Give { to, .. } => {
                said(Task, format!("gave {task} to {}", self.past_agent(to)))
            }
            TaskAct::Begin { .. } => said(Task, format!("began {task}")),
            TaskAct::Finish { result, .. } => with(Task, format!("sent {task} to review"), result),
            TaskAct::GiveBack { missing, .. } => {
                with(Decision, format!("gave back {task}"), missing)
            }
            TaskAct::Accept { .. } => said(Decision, format!("finished {task}")),
            TaskAct::Proof { tried, .. } => {
                with(Task, format!("reviewed {task}"), &tried.join("\n"))
            }
            TaskAct::Plan { goal: true, .. } => said(Task, format!("made {task} a goal")),
            TaskAct::Plan { note, .. } => with(Task, format!("planned {task}"), note),
            TaskAct::Risk { risk, .. } => {
                said(Decision, format!("said about {task}: {}", risk.words()))
            }
            TaskAct::Wait { what, .. } if what.trim().is_empty() => {
                said(Task, format!("said that {task} waits for nothing now"))
            }
            TaskAct::Wait { what, .. } => with(Task, format!("said what {task} waits for"), what),
            TaskAct::Stop { why, .. } => with(Task, format!("put {task} back to To do"), why),
            TaskAct::Review { by, .. } => said(
                Task,
                format!("chose {} to review {task}", self.past_agent(by)),
            ),
            TaskAct::Move { to, why, .. } => {
                let to = match to {
                    TaskState::Later => "Later",
                    _ => "To do",
                };
                with(Task, format!("moved {task} to {to}"), why)
            }
            TaskAct::Cancel { why, .. } => with(Decision, format!("cancelled {task}"), why),
            TaskAct::Unclear { what, .. } => {
                with(Decision, format!("did not understand {task}"), what)
            }
            TaskAct::Allow { .. } => said(Decision, format!("allowed {task}")),
            TaskAct::Comment { text, .. } => with(Task, format!("commented on {task}"), text),
            TaskAct::Propose { draft, .. } => {
                said(Task, format!("proposed {}", quoted(&draft.title)))
            }
            TaskAct::Judge { verdict, note, .. } => {
                let what = match verdict {
                    Judged::Added => "added a proposal as a task",
                    Judged::Changed => "changed a task for a proposal",
                    Judged::Joined => "joined a proposal with a task",
                    Judged::Refused => "refused a proposal",
                };
                with(Decision, what.to_owned(), note)
            }
            TaskAct::Written { what, .. } => {
                with(Task, format!("wrote {task}, and did not test it yet"), what)
            }
            TaskAct::Time { .. } => said(Task, format!("set the time of {task}")),
            TaskAct::Priority { priority, .. } => said(
                Task,
                format!(
                    "set the priority of {task}: {}",
                    priority.word().to_lowercase()
                ),
            ),
            TaskAct::Gate { check, set, .. } => {
                let check = check.word();
                let words = match set {
                    Some(GateSet::On) => format!("turned \"{check}\" on for {task}"),
                    Some(GateSet::Off) => format!("turned \"{check}\" off for {task}"),
                    Some(GateSet::Once) => format!("let {task} pass \"{check}\" once"),
                    None => format!("gave {task} the check \"{check}\" of its project"),
                };
                said(Decision, words)
            }
            TaskAct::Ran { .. }
            | TaskAct::Checked { .. }
            | TaskAct::Follow { .. }
            | TaskAct::Carried { .. }
            | TaskAct::PutAway { .. } => None,
        }
    }
}
