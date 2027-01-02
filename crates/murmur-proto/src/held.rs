//! Why a task cannot take its next step yet: what murmur makes sure of by the level of
//! its project.

use std::fmt;

use murmur_core::{Diagnostic, Label};

use crate::{LOOSE_TASKS, MAX_GOAL_TASKS, MOST_POINTS, Risk, TaskState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// It has so many points, and the reviewer says what it tried for so many.
    NoProof {
        points: usize,
        said: usize,
    },
    /// What it says about one point is no proof. This is why.
    PoorProof(String),
    /// The reviewer did nothing but read the task.
    NothingTried,
    /// This one waits for the review of the same agent.
    ReviewFirst(String),
    /// "Done when" has so many points.
    TooBig(usize),
    /// Another one comes before it.
    NotReady {
        after: String,
        state: TaskState,
    },
    /// The Human has not answered so many questions about it.
    QuestionOpen(usize),
    /// Only the Human lets somebody go on with it. `None`: with every task there.
    Careful(Option<Risk>),
    /// This one is a goal, so nobody works on it directly.
    Goal(String),
    GoalFull,
    /// It would have to be done before itself, by the order of this one.
    Circle(String),
    /// The lead made many tasks that belong to no goal.
    NeedsGoal,
    /// This command did not end well after the last change of its worker.
    NoCheck(String),
    /// This agent works in the same folder now.
    SameCopy(Label),
    /// This project is in its phase Test.
    TestPhase(String),
    /// So many agents write at once already.
    ManyWrite(usize),
    /// Nobody runs tests now, so the task is only written.
    Quiet(String),
}

impl fmt::Display for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoProof { points, said } => write!(
                f,
                "the task has {points} to check, and you say what you tried for {said}"
            ),
            Self::PoorProof(why) => f.write_str(why),
            Self::NothingTried => {
                f.write_str("you did nothing since you got it for review but read the task")
            }
            Self::ReviewFirst(key) => write!(f, "{key} waits for your review first"),
            Self::TooBig(points) => write!(
                f,
                "\"done when\" has {points} points, not {MOST_POINTS} at most"
            ),
            Self::NotReady { after, state } => write!(
                f,
                "{after} comes first, and it is in the state \"{}\"",
                state.word()
            ),
            Self::QuestionOpen(1) => f.write_str("the Human has not answered a question about it"),
            Self::QuestionOpen(count) => {
                write!(f, "the Human has not answered {count} questions about it")
            }
            Self::Careful(Some(risk)) => {
                write!(f, "it needs the Human's yes, since {}", risk.words())
            }
            Self::Careful(None) => f.write_str("each task needs the Human's yes here"),
            Self::Goal(key) => write!(f, "{key} is a goal, and its tasks are the work"),
            Self::GoalFull => write!(f, "a goal has {MAX_GOAL_TASKS} tasks at most"),
            Self::Circle(key) => write!(f, "{key} waits for this task already"),
            Self::NoCheck(command) => write!(
                f,
                "murmur did not see `{command}` end well after your last change"
            ),
            Self::SameCopy(agent) => {
                write!(f, "{agent} works in the same copy of the files")
            }
            Self::TestPhase(project) => {
                write!(
                    f,
                    "{project} is in its test phase, in which no new task begins"
                )
            }
            Self::ManyWrite(count) => write!(f, "{count} agents write already"),
            Self::Quiet(command) => write!(
                f,
                "murmur did not see `{command}` end well after your last change, and it is not \
                 your turn to run it"
            ),
            Self::NeedsGoal => write!(
                f,
                "there are {LOOSE_TASKS} new tasks within a day that belong to no goal"
            ),
        }
    }
}

impl std::error::Error for Held {}

impl Diagnostic for Held {
    fn code(&self) -> &'static str {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => "task.no_proof",
            Self::NothingTried => "task.nothing_tried",
            Self::ReviewFirst(_) => "task.review_first",
            Self::TooBig(_) | Self::GoalFull => "task.too_big",
            Self::NotReady { .. } => "task.not_ready",
            Self::QuestionOpen(_) => "task.question_open",
            Self::Careful(_) => "task.careful",
            Self::Goal(_) => "task.goal",
            Self::Circle(_) => "task.circle",
            Self::NeedsGoal => "task.needs_goal",
            Self::NoCheck(_) => "task.no_check",
            Self::SameCopy(_) => "task.same_copy",
            Self::TestPhase(_) | Self::ManyWrite(_) | Self::Quiet(_) => "task.pace",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => {
                "nobody accepts a result here without proof for each point"
            }
            Self::NothingTried => "a report is no proof, so a reviewer tries the real result",
            Self::ReviewFirst(_) => "work that is nearly done comes before new work",
            Self::TooBig(_) => "somebody has to check a task in one go",
            Self::GoalFull => "somebody has to check a goal in one go",
            Self::NotReady { .. } => "this task builds on it",
            Self::QuestionOpen(_) => "without the answer, the work can be for nothing",
            Self::Careful(_) => "a mistake would harm people, so the Human says yes first",
            Self::Goal(_) => "a goal is done when its tasks are",
            Self::Circle(_) => "then nobody could begin either of them",
            Self::NeedsGoal => "nobody would look whether all of it works together",
            Self::NoCheck(_) => "the Human wants it to pass before a task is finished",
            Self::SameCopy(_) => "two tasks at once would mix up their changes",
            Self::TestPhase(_) => "what is written is tested first",
            Self::ManyWrite(_) => "the Human chose how many agents write at once",
            Self::Quiet(_) => "too many tests at once slow everybody down",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NoProof { .. } | Self::PoorProof(_) => {
                "say in `tried` for each point, in order, what you did and what you saw"
            }
            Self::NothingTried => {
                "use the result as somebody would who needs it, and decide then. If you cannot, \
                 say `waiting` with what for"
            }
            Self::ReviewFirst(_) => "accept it, give it back, or say what it waits for",
            Self::TooBig(_) => "split it into several tasks",
            Self::GoalFull => "make two goals, each with a result of its own",
            Self::Quiet(_) => "say `written` with the commit. murmur tells you when you can test",
            Self::NotReady { .. }
            | Self::QuestionOpen(_)
            | Self::TestPhase(_)
            | Self::ManyWrite(_) => {
                "do nothing: murmur hands it out by itself as soon as that is so"
            }
            Self::NoCheck(_) => {
                "run exactly this command with nothing added, not in the background, and repair \
                 what it finds. Then say `finished` again"
            }
            Self::SameCopy(_) => {
                "do nothing: murmur hands it out by itself when that task is finished. With a \
                 copy of its own, such as a git worktree, an agent need not wait"
            }
            Self::Careful(_) => "wait: murmur asks the Human, and tells you when they said yes",
            Self::Goal(_) => "give one of its tasks to an agent",
            Self::Circle(_) => "leave one of the two out of `after`",
            Self::NeedsGoal => {
                "create a goal with `goal`, and its tasks with `part_of`. Put this task into it \
                 too, if it belongs there"
            }
        }
        .into()
    }
}
