//! What the tools for tasks take. An agent reads the comments here as their description.

use rmcp::schemars::{self, JsonSchema};
use serde::Deserialize;

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TasksArguments {
    /// Show this one in full, such as SHOP-12
    #[serde(default)]
    pub(super) task: Option<String>,
    /// Only those of this project, by its key, such as SHOP
    #[serde(default)]
    pub(super) project: Option<String>,
    /// Also those that are done or cancelled
    #[serde(default)]
    pub(super) closed: bool,
    /// Instead of tasks, read how to work with them here
    #[serde(default)]
    pub(super) how: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Danger {
    Nothing,
    /// Somebody can lose money
    Money,
    /// Others can see what is private
    PrivateData,
    /// The wrong people can get in, or the right ones cannot
    Access,
    /// It cannot be undone, such as when something is deleted
    NoWayBack,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum PriorityWord {
    /// Everything else waits for it
    Urgent,
    High,
    Medium,
    Low,
    /// Takes the priority away
    None,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct QuestionArguments {
    /// One question, in simple words
    pub(super) ask: String,
    /// What you would do without an answer. The Human can choose it with one click
    pub(super) proposed: String,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskPlanArguments {
    /// Such as SHOP-12
    pub(super) task: String,
    /// The key of the goal that it is a part of, such as SHOP-10
    #[serde(default)]
    pub(super) part_of: Option<String>,
    /// The keys of all tasks that have to be done before it. murmur holds it back until then
    #[serde(default)]
    pub(super) after: Option<Vec<String>>,
    /// The worst that can happen if it is done wrong. With anything but nothing, the Human allows it first and finishes it. Only the Human can take that back
    #[serde(default)]
    pub(super) can_go_wrong: Option<Danger>,
    /// At most 3 questions that only the Human can answer, and without which the work could be for nothing. Nobody begins it before the answers
    #[serde(default)]
    pub(super) questions: Vec<QuestionArguments>,
    /// How important it is. Agents get urgent tasks before high ones. Leave it out if nobody said so
    #[serde(default)]
    pub(super) priority: Option<PriorityWord>,
    /// The day until which it has to be done, such as 2027-01-05. With none nobody waits for it
    #[serde(default)]
    pub(super) due: Option<String>,
    /// How many minutes the work should take. murmur says when it takes longer
    #[serde(default)]
    pub(super) expected_minutes: Option<u64>,
    /// Repeats exactly the same after it was refused, because the refusal is wrong here
    #[serde(default)]
    pub(super) sure: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskNewArguments {
    /// 10 to 80 characters: what somebody can do or gets afterwards. No code, no "how"
    pub(super) title: String,
    /// What it is good for, in one or two sentences
    pub(super) why: String,
    /// How anybody can tell that it is done, without knowing the code: 1 to 5 points, and each is one thing that somebody can try
    pub(super) done_when: Vec<String>,
    /// What is not part of it. Leave it out if that is clear
    #[serde(default)]
    pub(super) not: String,
    /// The key of its project, such as SHOP. Only needed if the agents of the room have several
    #[serde(default)]
    pub(super) project: Option<String>,
    /// Only an idea for later, which nobody begins now
    #[serde(default)]
    pub(super) later: bool,
    /// It is a goal: a result that takes several tasks. Nobody gets it as work. Its tasks name it in `part_of`
    #[serde(default)]
    pub(super) goal: bool,
    /// The key of the goal that it is a part of, such as SHOP-10
    #[serde(default)]
    pub(super) part_of: Option<String>,
    /// The keys of all tasks that have to be done before it. murmur holds it back until then
    #[serde(default)]
    pub(super) after: Option<Vec<String>>,
    /// The worst that can happen if it is done wrong. With anything but nothing, the Human allows it first and finishes it. Needed for a new task, unless it is a goal
    #[serde(default)]
    pub(super) can_go_wrong: Option<Danger>,
    /// At most 3 questions that only the Human can answer, and without which the work could be for nothing. Nobody begins it before the answers
    #[serde(default)]
    pub(super) questions: Vec<QuestionArguments>,
    /// How important it is. Agents get urgent tasks before high ones. Leave it out if nobody said so
    #[serde(default)]
    pub(super) priority: Option<PriorityWord>,
    /// The day until which it has to be done, such as 2027-01-05. With none nobody waits for it
    #[serde(default)]
    pub(super) due: Option<String>,
    /// How many minutes the work should take. murmur says when it takes longer
    #[serde(default)]
    pub(super) expected_minutes: Option<u64>,
    /// The key of a task to write again with these texts, instead of a new one. From any agent but the lead it is a proposal
    #[serde(default)]
    pub(super) rewrite: Option<String>,
    /// Repeats exactly the same after it was refused, because the refusal is wrong here
    #[serde(default)]
    pub(super) sure: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskGiveArguments {
    /// Such as SHOP-12
    pub(super) task: String,
    /// agent@machine: a worker with the task's project, or for a review a reviewer with it, or the lead
    pub(super) to: String,
    /// What helps this agent, such as the folder, the branch or technical hints. Only it reads this
    #[serde(default)]
    pub(super) note: String,
    /// It reviews the task instead of doing it. Only for one that is in work or in review
    #[serde(default)]
    pub(super) review: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum Step {
    /// By a worker of its project: you take a task that nobody has, and begin it now
    Claim,
    /// By anybody: something to know about it. It changes nothing else
    Comment,
    /// By its worker: it is done, and somebody else should look at it
    Finished,
    /// By its worker: the work is done and nobody tested it yet. You can begin the next one
    Written,
    /// Something else has to happen first
    Waiting,
    /// What it waited for is there, and you go on
    GoesOn,
    /// You cannot do it, or the lead takes it back. It goes to "To do"
    Cannot,
    /// By its reviewer: something is missing
    GiveBack,
    /// By its reviewer: you tried it, and it does what it should
    Accept,
    /// By the lead: not now
    Later,
    /// By the lead: open it again, or take it out of "Later"
    ToDo,
    /// By the lead: nobody needs it any more
    Cancel,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskMoveArguments {
    /// Such as SHOP-12
    pub(super) task: String,
    pub(super) to: Step,
    /// Everybody can read it in Plane. Finished: what somebody can do now, without files or code. Written: what is there, and what has to be tested. Waiting: what for. Comment: what to know. Give back: everything that is missing. Else the reason. Not for accept, goes_on and claim
    #[serde(default)]
    pub(super) text: String,
    /// Only for finished: how you checked it yourself, and what the reviewer should look at. No paths and no agent@machine, since this is in Plane too: send those to the reviewer with `send`, before you finish
    #[serde(default)]
    pub(super) checked: String,
    /// Only for accept: one entry for each point of "done when", in their order, with 20 to 350 characters. What you did yourself, as somebody who needs the result, and what you saw. Everybody can read it in Plane, so no paths and no code
    #[serde(default)]
    pub(super) tried: Vec<String>,
    /// Only for written: the commit with your work, as `git rev-parse HEAD` shows it
    #[serde(default)]
    pub(super) commit: String,
    /// Repeats exactly the same after it was refused, because the refusal is wrong here
    #[serde(default)]
    pub(super) sure: bool,
}

#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct TaskCheckArguments {
    /// The task for which you check, such as SHOP-12
    pub(super) task: String,
    /// The whole command, in one line
    pub(super) command: String,
    /// The commit that you check, as `git rev-parse HEAD` shows it. Commit everything first
    pub(super) commit: String,
    /// Leave it out to ask whether the check has to run. After a run: whether it passed
    #[serde(default)]
    pub(super) passed: Option<bool>,
}
