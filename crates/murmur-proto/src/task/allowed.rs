//! Who may do what to a task, and what follows.

use serde::{Deserialize, Serialize};

use super::{TaskAct, TaskState};

/// What somebody is to a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPart {
    Human,
    Lead,
    /// The one that it is given to.
    Worker,
    /// The one who reviews it, and never worked on it.
    Reviewer,
    /// The daemon by itself.
    Murmur,
}

impl<A, T> TaskAct<A, T> {
    /// Who may do this to a task in a state, and into which state it goes. The
    /// one table for the engine, the tools and the screens. `None`: nobody, in
    /// this state. A new task has no state yet, so its answer is the same for all.
    pub fn allowed(&self, from: TaskState) -> Option<(&'static [TaskPart], TaskState)> {
        use TaskPart::{Human, Lead, Murmur, Reviewer, Worker};
        use TaskState::{Cancelled, Done, InWork, Later, Review, ToDo};
        const LEADS: &[TaskPart] = &[Human, Lead];
        Some(match (self, from) {
            (Self::New { later: true, .. }, _) => (LEADS, Later),
            (Self::New { .. }, _) => (LEADS, ToDo),
            (Self::Edit { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            // A worker only to itself, and only what nobody has. The engine knows that.
            (Self::Give { .. }, ToDo) => (&[Human, Lead, Worker], ToDo),
            (Self::Begin { .. }, ToDo) => (&[Murmur], InWork),
            (Self::Finish { .. }, InWork) => (&[Human, Worker], Review),
            (Self::GiveBack { .. }, Review) => (&[Human, Reviewer], InWork),
            (Self::Accept { .. }, Review) => (&[Human, Reviewer], Done),
            (Self::Proof { .. }, Review) => (&[Reviewer], Review),
            // The Human can also finish what never was in review.
            (Self::Accept { .. }, Later | ToDo | InWork) => (&[Human], Done),
            (Self::Wait { .. }, ToDo | InWork) => (&[Human, Lead, Worker], from),
            (Self::Wait { .. }, Review) => (&[Human, Lead, Reviewer], from),
            (Self::Plan { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Risk { .. }, Later | ToDo | InWork | Review) => {
                (&[Human, Lead, Worker, Reviewer], from)
            }
            (Self::Checked { .. }, InWork) => (&[Murmur], from),
            (Self::Written { .. }, InWork) => (&[Worker], from),
            (Self::Ran { .. }, InWork | Review) => (&[Worker, Reviewer], from),
            (Self::Time { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Priority { .. }, Later | ToDo | InWork | Review) => (LEADS, from),
            (Self::Gate { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Follow { to: InWork, .. }, Later | ToDo | Review) => (LEADS, InWork),
            (Self::Follow { to: Review, .. }, InWork) => (LEADS, Review),
            (Self::Stop { .. }, InWork) => (&[Human, Lead, Worker, Murmur], ToDo),
            (Self::Stop { .. }, ToDo) => (&[Human, Lead, Worker, Murmur], ToDo),
            (Self::Review { .. }, InWork | Review) => (LEADS, from),
            (Self::Move { to: ToDo, .. }, Later | Done | Cancelled) => (LEADS, ToDo),
            (Self::Move { to: Later, .. }, ToDo) => (LEADS, Later),
            // The lead only what an agent created. The engine knows which.
            (Self::Cancel { .. }, Later | ToDo | InWork | Review) => (LEADS, Cancelled),
            (Self::Unclear { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Allow { .. }, Later | ToDo | InWork | Review) => (&[Human], from),
            (Self::Comment { .. }, Later | ToDo | InWork | Review) => {
                (&[Human, Lead, Worker, Reviewer], from)
            }
            // Any agent. It is about no task yet.
            (Self::Propose { .. }, _) => (&[Worker, Reviewer], from),
            (Self::Judge { .. }, _) => (LEADS, from),
            (Self::Carried { .. }, _) => (&[Murmur], from),
            (Self::PutAway { .. }, _) => (&[Human], from),
            _ => return None,
        })
    }
}
