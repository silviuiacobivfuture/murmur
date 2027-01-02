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
    /// Whoever asks does not lead.
    LeadOnly,
    /// The lead has no task of its own while there is another agent.
    LeadFree,
    /// Notes for the next lead come only from one that leads or led.
    NotLeading,
    /// This one leads, and a room always has a lead.
    LeadStays(Label),
    /// Who leads, and where, is for murmur alone.
    LeadAlways,
    /// An agent has this task already: its key, and who.
    Taken(String, String),
    /// What is wrong with an answer to a proposal, as a sentence without a point.
    Proposal(String),
    /// So many proposals of this agent have no answer yet.
    Proposals(usize),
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
            Self::LeadOnly => f.write_str(
                "only the lead and the Human create tasks and goals, or change what they say",
            ),
            Self::LeadFree => f.write_str("the lead takes no task and no goal"),
            Self::NotLeading => f.write_str("only a lead writes notes for the next lead"),
            Self::LeadStays(agent) => {
                write!(
                    f,
                    "{agent} leads this room, so it cannot be removed or moved"
                )
            }
            Self::LeadAlways => f.write_str("nobody chooses, moves or removes a lead"),
            Self::Taken(key, agent) => write!(f, "{agent} has {key} already"),
            Self::Proposal(what) => f.write_str(what),
            Self::Proposals(count) => {
                write!(f, "{count} proposals of this agent wait for an answer")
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
            Self::LeadOnly => "task.lead_only",
            Self::LeadFree => "lead.no_tasks",
            Self::NotLeading => "lead.not_leading",
            Self::LeadStays(_) => "lead.stays",
            Self::LeadAlways => "lead.always",
            Self::Taken(..) => "task.taken",
            Self::Proposal(_) => "task.proposal",
            Self::Proposals(_) => "task.proposals_full",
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
            Self::LeadOnly => "one agent has to know the whole plan",
            Self::LeadFree => "a lead with a task of its own does not see what waits",
            Self::NotLeading => "the next lead goes on by what is in them",
            Self::LeadStays(_) => "a room always has a lead, and murmur looks after that",
            Self::LeadAlways => {
                "each room always has one lead, and murmur chooses it and its machine by itself"
            }
            Self::Taken(..) => "two agents would do the same work",
            Self::Proposal(_) => "each proposal gets one answer, and the agent hears it",
            Self::Proposals(_) => "the lead has to read each of them",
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
            Self::LeadOnly => {
                "propose it with `task_new`. The lead answers, and a proposal waits for the next \
                 lead if there is none"
            }
            Self::LeadFree => {
                "give it to another agent, or let one take it. Only an agent that is alone in \
                 the room leads and works"
            }
            Self::NotLeading => "send what you know to the lead with `send`",
            Self::LeadStays(_) => {
                "nothing. If this Claude is not to run any more, close it: then murmur chooses \
                 another lead, and you can remove this agent"
            }
            Self::LeadAlways => "nothing; `murmur lead` shows who leads, and why",
            Self::Taken(..) => "take another task that has no worker; `tasks` lists them",
            Self::Proposal(_) => "`tasks` lists the proposals that wait. Look at them again",
            Self::Proposals(_) => "wait for the answers, or put several into one proposal",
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
