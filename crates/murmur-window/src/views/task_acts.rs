//! What can be done to a task, with the words for it. Who may do what is in
//! `TaskAct::allowed`.

use murmur_core::Address;
use murmur_proto::{
    Finisher, Mark, NamedAct, Sender, TaskAct, TaskAsk, TaskInfo, TaskPart, TaskState,
};

use crate::icons;

/// What the Human can press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Allow,
    Accept,
    GiveBack,
    Give,
    ToDo,
    Unclear,
    Wait,
    Comment,
    Review,
    ToReview,
    Stop,
    Later,
    PutAway,
    Cancel,
}

/// The field that an act needs.
pub struct Words {
    pub label: &'static str,
    /// What becomes of what is written there.
    pub help: &'static str,
    pub is_optional: bool,
}

const fn words(label: &'static str, help: &'static str) -> Option<Words> {
    Some(Words {
        label,
        help,
        is_optional: false,
    })
}

impl Act {
    pub const ALL: [Self; 14] = [
        Self::Allow,
        Self::Accept,
        Self::GiveBack,
        Self::Give,
        Self::ToDo,
        Self::Unclear,
        Self::Wait,
        Self::Comment,
        Self::Review,
        Self::ToReview,
        Self::Stop,
        Self::Later,
        Self::PutAway,
        Self::Cancel,
    ];

    pub fn icon(self) -> &'static str {
        match self {
            Self::Allow | Self::Accept | Self::PutAway => icons::CHECK,
            Self::GiveBack => icons::ARROW_BEND_UP_LEFT,
            Self::Give => icons::PAPER_PLANE_RIGHT,
            Self::ToDo => icons::ARROW_UP,
            Self::Unclear | Self::Comment => icons::CHAT_TEXT,
            Self::Wait | Self::Later => icons::CLOCK,
            Self::Review => icons::USER,
            Self::ToReview => icons::CHECKS,
            Self::Stop => icons::ARROW_DOWN,
            Self::Cancel => icons::X,
        }
    }

    pub fn word(self, state: TaskState) -> &'static str {
        match self {
            Self::Allow => "Allow",
            Self::Accept => "Finish",
            Self::GiveBack => "Give back",
            Self::Give => "Give to an agent",
            Self::ToDo if !state.is_open() => "Open again",
            Self::ToDo => "Move to To do",
            Self::Unclear => "Not clear to me",
            Self::Wait => "Say what it waits for",
            Self::Review => "Choose who reviews it",
            Self::ToReview => "Send to review",
            Self::Comment => "Write a comment",
            Self::Stop => "Take it back",
            Self::Later => "Move to Later",
            Self::PutAway => "Put it away",
            Self::Cancel => "Cancel the task",
        }
    }

    /// The same for this task. Of a goal it says that all of it is meant.
    pub fn word_for(self, task: &TaskInfo) -> &'static str {
        match self {
            Self::Accept if task.place.goal => "Finish the goal",
            Self::Cancel if task.place.goal => "Stop the goal",
            _ => self.word(task.state),
        }
    }

    /// What is said afterwards, before the name of the task.
    pub fn done(self) -> &'static str {
        match self {
            Self::Allow => "Your agents may begin",
            Self::Accept => "Finished",
            Self::GiveBack => "Gave back",
            Self::Give => "Gave",
            Self::ToDo => "Moved to To do",
            Self::Unclear => "Told the lead about",
            Self::Wait => "Noted for",
            Self::Review => "Named the reviewer of",
            Self::ToReview => "Sent to review",
            Self::Comment => "Wrote about",
            Self::Stop => "Took back",
            Self::Later => "Moved to Later",
            Self::PutAway => "Put away",
            Self::Cancel => "Cancelled",
        }
    }

    pub fn words(self) -> Option<Words> {
        match self {
            Self::Allow | Self::Accept | Self::Review | Self::PutAway => None,
            Self::GiveBack => words(
                "What is missing?",
                "Its agent reads this and goes on with the task.",
            ),
            Self::Give => Some(Words {
                label: "Anything to add?",
                help: "The agent gets the task with this message.",
                is_optional: true,
            }),
            Self::ToDo => words("Why?", "The lead reads this and gives it to an agent."),
            Self::Unclear => words(
                "What is not clear?",
                "The lead writes the task again in simpler words.",
            ),
            Self::Wait => Some(Words {
                label: "What has to happen first?",
                help: "It keeps its state, and everybody sees why it does not go on. Leave it \
                       empty once it waits for nothing.",
                is_optional: true,
            }),
            Self::Comment => words(
                "What should everybody know?",
                "It stands with the task, and changes nothing else.",
            ),
            Self::ToReview => words(
                "What is possible now?",
                "Somebody who did not work on it tries this.",
            ),
            Self::Stop => words("Why?", "It goes back to To do, and its agent stops."),
            Self::Later => words("Why?", "Nobody begins it until you move it back."),
            Self::Cancel => words(
                "Why?",
                "Nobody works on it any more. You can open it again.",
            ),
        }
    }

    /// Under its name in the menu.
    pub fn about(self) -> &'static str {
        match self.words() {
            _ if self == Self::PutAway => {
                "The task stays as it is. murmur only hides what Plane refused."
            }
            _ if self == Self::Accept => "It is done then. You can open it again.",
            _ if self == Self::Allow => "Your agents may begin it then.",
            Some(words) => words.help,
            None => "Somebody who did not work on it looks at the result.",
        }
    }

    pub fn needs_agent(self) -> bool {
        matches!(self, Self::Give | Self::Review)
    }

    /// `None` if it needs an agent and has none.
    pub fn ask(self, task: &str, text: &str, who: Option<&Address>, sure: bool) -> Option<TaskAsk> {
        let (task, text) = (task.to_owned(), text.trim().to_owned());
        let to = |state, why| TaskAct::Move {
            task: task.clone(),
            to: state,
            why,
        };
        let act: NamedAct = match self {
            Self::Allow => TaskAct::Allow { task, text: None },
            Self::Accept => TaskAct::Accept { task },
            Self::GiveBack => TaskAct::GiveBack {
                task,
                missing: text,
            },
            Self::Give => TaskAct::Give {
                task,
                to: who?.clone(),
                note: text,
            },
            Self::ToDo => to(TaskState::ToDo, text),
            Self::Later => to(TaskState::Later, text),
            Self::Unclear => TaskAct::Unclear { task, what: text },
            Self::Wait => TaskAct::Wait { task, what: text },
            Self::Review => TaskAct::Review {
                task,
                by: who?.clone(),
            },
            // The sheet says how it was checked, see `overlays/task/send.rs`.
            Self::ToReview => TaskAct::Finish {
                task,
                result: text,
                checked: String::new(),
            },
            Self::Comment => TaskAct::Comment { task, text },
            Self::Stop => TaskAct::Stop { task, why: text },
            Self::PutAway => TaskAct::PutAway {
                task,
                acts: Vec::new(),
            },
            Self::Cancel => TaskAct::Cancel { task, why: text },
        };
        Some(TaskAsk::Act {
            from: Sender::User,
            act,
            sure,
        })
    }

    fn is_possible(self, state: TaskState) -> bool {
        let nobody = nobody();
        let Some(TaskAsk::Act { act, .. }) = self.ask("", "", nobody.as_ref(), false) else {
            return false;
        };
        may(&act, state, TaskPart::Human)
    }
}

/// Only to ask what is possible, which does not depend on the agent.
fn nobody() -> Option<Address> {
    "a@b".parse().ok()
}

fn may(act: &NamedAct, state: TaskState, part: TaskPart) -> bool {
    act.allowed(state)
        .is_some_and(|(parts, _)| parts.contains(&part))
}

/// Somebody else wrote it, or it is risky.
pub fn is_asked(task: &TaskInfo) -> bool {
    task.place.asks_first || task.marks.contains(&Mark::Foreign)
}

/// Nobody works on a goal itself.
const OF_GOALS: [Act; 6] = [
    Act::Comment,
    Act::Accept,
    Act::Cancel,
    Act::Unclear,
    Act::PutAway,
    Act::Allow,
];

/// What the Human can do with a task now, the two that fit best first.
pub fn acts_of(task: &TaskInfo) -> Vec<Act> {
    let has = |fits: fn(&Mark) -> bool| task.marks.iter().any(fits);
    // Plane never took the task itself, so nothing else can be done to it.
    if has(|mark| matches!(mark, Mark::Refused { unmade: true, .. })) {
        return vec![Act::PutAway];
    }
    let is_refused = has(|mark| matches!(mark, Mark::Refused { .. }));
    let is_yours = has(|mark| matches!(mark, Mark::Refused { yours: true, .. }));
    let is_asked = is_asked(task);
    let is_goal = task.place.goal && task.state.is_open();
    let fitting: &[Act] = match task.state {
        _ if is_goal && task.marks.contains(&Mark::NeedsFinish) => &[Act::Accept, Act::Cancel],
        _ if is_goal => &[Act::Cancel],
        _ if is_asked => &[Act::Allow, Act::Cancel],
        TaskState::Later => &[Act::ToDo, Act::Accept],
        TaskState::ToDo => &[Act::Give, Act::Accept],
        TaskState::InWork => &[Act::Accept, Act::Stop],
        TaskState::Review => &[Act::Accept, Act::GiveBack],
        TaskState::Done | TaskState::Cancelled => &[Act::ToDo],
    };
    let first: Vec<_> = is_yours.then_some(Act::PutAway).into_iter().collect();
    let first = [first.as_slice(), fitting].concat();
    let makes_sense = |act: &Act| match act {
        _ if is_goal && !OF_GOALS.contains(act) => false,
        Act::PutAway => is_refused,
        Act::Allow => is_asked,
        Act::Give => !is_asked,
        Act::Stop => task.worker.is_some(),
        _ => true,
    };
    let rest = Act::ALL.into_iter().filter(|act| !first.contains(act));
    let first = first.iter().copied();
    first
        .chain(rest)
        .filter(|act| act.is_possible(task.state) && makes_sense(act))
        .collect()
}

/// What somebody else can do with a task in this state, in words.
pub fn others_can(state: TaskState, part: TaskPart, finisher: Finisher) -> String {
    let (task, text) = (String::new, String::new);
    let Some(who) = nobody() else {
        return String::new();
    };
    let to = |state| TaskAct::Move {
        task: task(),
        to: state,
        why: text(),
    };
    let all: [(&str, NamedAct); 10] = [
        (
            "send it to review",
            TaskAct::Finish {
                task: task(),
                result: text(),
                checked: text(),
            },
        ),
        ("finish it", TaskAct::Accept { task: task() }),
        (
            "give it back",
            TaskAct::GiveBack {
                task: task(),
                missing: text(),
            },
        ),
        (
            "say what it waits for",
            TaskAct::Wait {
                task: task(),
                what: text(),
            },
        ),
        (
            "stop",
            TaskAct::Stop {
                task: task(),
                why: text(),
            },
        ),
        (
            "give it to an agent",
            TaskAct::Give {
                task: task(),
                to: who.clone(),
                note: text(),
            },
        ),
        (
            "name who reviews it",
            TaskAct::Review {
                task: task(),
                by: who,
            },
        ),
        ("move it to To do", to(TaskState::ToDo)),
        ("move it to Later", to(TaskState::Later)),
        (
            "write it again",
            TaskAct::Edit {
                task: task(),
                draft: murmur_proto::TaskDraft {
                    title: text(),
                    why: text(),
                    done_when: text(),
                    not: text(),
                },
            },
        ),
    ];
    let is_theirs = |act: &NamedAct| {
        !(matches!(act, TaskAct::Accept { .. }) && finisher == Finisher::Human)
            && may(act, state, part)
    };
    let can: Vec<_> = all
        .iter()
        .filter(|(_, act)| is_theirs(act))
        .map(|(words, _)| *words)
        .collect();
    match can.as_slice() {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [first @ .., last] => format!("{} or {last}", first.join(", ")),
    }
}

#[cfg(test)]
mod tests;
