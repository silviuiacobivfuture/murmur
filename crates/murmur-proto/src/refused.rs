//! Why murmur refuses what is new in 0.4.0. One list for the engine, the daemon
//! and the tools, so that each reason has one code and one text.

mod words;

use murmur_core::Diagnostic;

use crate::{Held, LimitRefused, TaskPart, TaskState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// This version has the request, but not yet what it asks for.
    NotBuilt,

    ChangeUnknown,
    /// Somebody answered it before.
    ChangeAnswered,
    /// The outcome is not the one that was shown.
    ChangeOutdated,
    /// Made by a later version of murmur.
    ChangeUnreadable,
    /// So many requests are open.
    ChangesFull(usize),
    /// The Human said no to the same less than a day ago.
    ChangeRepeated,
    /// Something typed in a Claude, more than an hour ago.
    TypedOver,
    TypedFull,
    /// It loosens something, and the room has no PIN.
    ChangeNeedsPin,
    /// Whoever asks cannot say yes.
    ChangeByHand,
    /// It would change nothing.
    ChangeNothing,

    RoomText {
        field: &'static str,
        count: usize,
        most: usize,
    },
    /// All agents of a room together have so many projects.
    RoomProjects(usize),
    /// It has no lead, or nobody who works.
    RoomNotReady(&'static str),
    /// The agent has this task, so its project stays.
    ProjectInUse(String),
    /// Another room of this machine works in the project.
    ProjectElsewhere {
        project: String,
        room: String,
    },

    TasksOff,
    /// Tasks are on, but no agent of the room has a project.
    NoProject,
    TaskUnknown(String),
    TaskNotAllowed {
        state: TaskState,
        /// Empty if nobody can, in this state.
        who: &'static [TaskPart],
    },
    /// What is wrong with its text, as a sentence without a point.
    TaskForm(String),
    /// There are open ones that say nearly the same, by their keys.
    TaskAlike(Vec<String>),
    /// The agent works on this one already.
    TaskBusy(String),
    /// It is different from what was seen. This is what changed.
    TaskChanged(String),
    TaskOwnWork,
    Held(Held),
    /// A limit, or a rule with an end.
    Limit(LimitRefused),
    /// A rule for writing and testing that cannot be. This is why.
    Pace(String),
    /// This check cannot be changed for a task. This is why.
    Gate(String),
    /// Neither the role nor the project fits.
    TaskWrongAgent {
        agent: String,
        why: String,
    },
    TaskTooMany(usize),
    /// It has something that must not go to Plane.
    TaskPrivate(String),

    PlaneNotConnected,
    /// A project that no agent here works in.
    PlaneProject(String),
    /// The machine that has the key is away.
    PlaneNoKey,
    /// The key belongs to the Human.
    PlaneOwnAccount(String),
    /// The key is of somebody else than the account that it should be for.
    PlaneOtherAccount(String),
    /// The Human has no account with this name.
    PlaneAccountUnknown(String),
    /// It has the name of another account.
    PlaneNameTaken(String),
    /// Agents work in the project that should leave the room.
    ProjectUsed {
        project: String,
        agent: String,
    },
    /// A project there has no place for this state.
    PlaneState {
        project: String,
        state: TaskState,
    },

    Template(String),
    TemplateUnknown(String),
    TemplatesFull(usize),
    TemplateBuiltIn(String),

    /// It cannot wait, so it is refused at once.
    Versions {
        machine: String,
        theirs: String,
        ours: String,
    },
    NotRoomOwner,
    /// The page has no PIN and is not open on the machine itself.
    OnlyHere(String),
    /// A machine cannot get this version, since there is no release of it.
    NotReleased(String),
    /// The Human turned the log off for agents.
    LogClosed,
    /// Told, and not refused: something has the name of murmur from before that was
    /// kept for murmur itself.
    CalledMurmur {
        what: &'static str,
        name: String,
    },
    /// Told, and not refused: an agent was called lead and does not lead.
    NameFreed {
        old: String,
        new: String,
    },
}

fn who(parts: &[TaskPart]) -> String {
    let words = parts.iter().filter_map(|part| match part {
        TaskPart::Human => Some("the Human"),
        TaskPart::Lead => Some("the lead"),
        TaskPart::Worker => Some("its worker"),
        TaskPart::Reviewer => Some("its reviewer"),
        TaskPart::Murmur => None,
    });
    let words: Vec<_> = words.collect();
    match words.split_last() {
        None => "nobody".into(),
        Some((last, [])) => (*last).into(),
        Some((last, rest)) => format!("{} or {last}", rest.join(", ")),
    }
}

impl std::error::Error for Refused {}

impl Diagnostic for Refused {
    fn code(&self) -> &'static str {
        match self {
            Self::NotBuilt => "request.not_built",
            Self::ChangeUnknown => "change.unknown",
            Self::ChangeAnswered => "change.answered",
            Self::ChangeOutdated => "change.outdated",
            Self::ChangeUnreadable => "change.unreadable",
            Self::ChangesFull(_) => "change.too_many",
            Self::ChangeRepeated => "change.refused",
            Self::TypedOver => "typed.over",
            Self::TypedFull => "typed.full",
            Self::ChangeNeedsPin => "change.needs_pin",
            Self::ChangeByHand => "change.by_hand",
            Self::ChangeNothing => "change.nothing",
            Self::RoomText { .. } => "room.text_too_long",
            Self::RoomProjects(_) => "room.projects",
            Self::RoomNotReady(_) => "room.not_ready",
            Self::ProjectInUse(_) => "project.in_use",
            Self::ProjectElsewhere { .. } => "project.elsewhere",
            Self::TasksOff => "task.off",
            Self::NoProject => "task.no_project",
            Self::TaskUnknown(_) => "task.unknown",
            Self::TaskNotAllowed { .. } => "task.not_allowed",
            Self::TaskForm(_) => "task.form",
            Self::TaskAlike(_) => "task.alike",
            Self::TaskBusy(_) => "task.busy",
            Self::TaskChanged(_) => "task.changed",
            Self::TaskOwnWork => "task.own_work",
            Self::Held(held) => held.code(),
            Self::Limit(problem) => problem.code(),
            Self::Pace(_) => "task.pace_rule",
            Self::Gate(_) => "task.gate",
            Self::TaskWrongAgent { .. } => "task.wrong_agent",
            Self::TaskTooMany(_) => "task.too_many",
            Self::TaskPrivate(_) => "task.private",
            Self::PlaneNotConnected => "plane.not_connected",
            Self::PlaneProject(_) => "plane.project",
            Self::PlaneNoKey => "plane.no_key",
            Self::PlaneOwnAccount(_) => "plane.own_account",
            Self::PlaneOtherAccount(_) => "plane.other_account",
            Self::PlaneAccountUnknown(_) => "plane.account_unknown",
            Self::PlaneNameTaken(_) => "plane.name_taken",
            Self::ProjectUsed { .. } => "room.project_used",
            Self::PlaneState { .. } => "plane.state",
            Self::Template(_) => "template.invalid",
            Self::TemplateUnknown(_) => "template.unknown",
            Self::TemplatesFull(_) => "template.too_many",
            Self::TemplateBuiltIn(_) => "template.built_in",
            Self::Versions { .. } => "versions.differ",
            Self::NotRoomOwner => "room.not_owner",
            Self::OnlyHere(_) => "room.only_here",
            Self::NotReleased(_) => "versions.not_released",
            Self::LogClosed => "log.closed",
            Self::CalledMurmur { .. } => "name.reserved",
            Self::NameFreed { .. } => "agent.name_freed",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotBuilt => "it is made ready for a later version",
            Self::ChangeUnknown => "it was withdrawn, is too old, or was made in another room",
            Self::ChangeAnswered => "the first answer counts, on whichever machine it was given",
            Self::ChangeOutdated => "agents or settings changed after it was shown",
            Self::ChangeUnreadable => "this machine cannot show what you would allow",
            Self::ChangesFull(_) => "many requests at once make it easy to allow the wrong one",
            Self::ChangeRepeated => "after a no, the same request is refused for a day",
            Self::TypedOver => "what is typed in a Claude waits for a yes for one hour",
            Self::TypedFull => "an agent can type them too, and must not flood the Human",
            Self::ChangeNeedsPin => {
                "it lets more pass without you, and without a PIN any program here could allow it"
            }
            Self::ChangeByHand => "a program or an agent must not loosen what protects the Human",
            Self::ChangeNothing => "nothing would be different afterwards",
            Self::RoomText { .. } => "agents read it each time they start",
            Self::RoomProjects(_) => "more would not fit on a screen, or be read by an agent",
            Self::RoomNotReady(_) => "the lead hands out the work, and a worker does it",
            Self::ProjectInUse(_) => "an agent works in one project, and its tasks are there",
            Self::ProjectElsewhere { .. } => "two leads would hand out the same tasks",
            Self::TasksOff => "the Human has to connect Plane and turn tasks on for the room",
            Self::NoProject => "the room works on the projects that its agents have",
            Self::TaskUnknown(_) => {
                "it was deleted, belongs to a project that no agent here has, or was not read yet"
            }
            Self::TaskNotAllowed { .. } => "a task goes from one state to the next in a fixed way",
            Self::TaskForm(_) => "everybody should understand a task, also without the code",
            Self::TaskAlike(_) => "the same work would be done twice",
            Self::TaskBusy(_) => "an agent works on one task at a time",
            Self::TaskChanged(_) => "Plane counts, and nothing was written there",
            Self::TaskOwnWork => "somebody else has to look at it",
            Self::Held(held) => return held.why(),
            Self::Limit(problem) => problem.why(),
            Self::Pace(_) => "agents could then not work",
            Self::Gate(_) => "it would change nothing",
            Self::TaskWrongAgent { .. } => {
                "a worker needs that role, and the project of the task"
            }
            Self::TaskTooMany(_) => "a mistake could otherwise fill Plane with tasks",
            Self::TaskPrivate(_) => "everybody in the project can read it in Plane",
            Self::PlaneNotConnected => "tasks are kept in Plane, and murmur has no key for one",
            Self::PlaneProject(_) => "agents only reach projects that the Human gave to one of them",
            Self::PlaneNoKey => "a key that was typed until version 0.8 is on one machine only; it goes to all others by itself once that one is on",
            Self::PlaneOtherAccount(_) => "a new key replaces the old one of the same account only, so that tasks stay with who wrote them",
            Self::PlaneAccountUnknown(_) => "it was disconnected, or has another name",
            Self::PlaneNameTaken(_) => "you could not tell the two apart",
            Self::ProjectUsed { .. } => "the projects of its agents belong to a room",
            Self::PlaneState { .. } => {
                "a task has the same state in Plane as here, so nothing was changed"
            }
            Self::PlaneOwnAccount(_) => {
                "what agents do in Plane would look as if you did it, and they could reach all \
                 that you can"
            }
            Self::Template(_) => "agents would read it as the rules of their room",
            Self::TemplateUnknown(_) => "it was deleted, or has another name",
            Self::TemplatesFull(_) => "more would be hard to choose from",
            Self::TemplateBuiltIn(_) => "it comes with every version",
            Self::Versions { .. } => "machines with different versions do no work together",
            Self::NotRoomOwner => "only the Human who owns a room can change this",
            Self::OnlyHere(_) => "anybody who can open the page could do it otherwise",
            Self::NotReleased(_) => "a build of your own cannot be downloaded by other machines",
            Self::LogClosed => "the Human turned this off in Settings",
            Self::CalledMurmur { .. } => {
                "it could be mistaken for murmur, so nothing new can be called that"
            }
            Self::NameFreed { .. } => "only the agent that leads the room can be called that",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::NotBuilt => "update murmur with `murmur update`",
            Self::ChangeUnknown | Self::ChangeAnswered => "`murmur requests` shows what waits now",
            Self::ChangeOutdated => "look at the new outcome, and answer again",
            Self::ChangeUnreadable => {
                "update this machine first with `murmur update`, or answer on a newer one"
            }
            Self::ChangesFull(_) => "wait until the Human answered some of them",
            Self::ChangeRepeated => "do not ask again; the Human can change it themselves",
            Self::TypedOver => "type the command again",
            Self::TypedFull => "answer those that wait, or run the command in a terminal",
            Self::ChangeNeedsPin => "set one with `murmur pin set`, then try again",
            Self::ChangeByHand => {
                "answer in murmur's window, on its page, or with `murmur requests` in a terminal"
            }
            Self::ChangeNothing => "there is nothing to do",
            Self::RoomText { .. } => "make it shorter",
            Self::RoomProjects(_) => "take a project from all of its agents first",
            Self::RoomNotReady(_) => "add one with `murmur room agents`",
            Self::ProjectInUse(_) => "finish that task first, or give it to somebody else",
            Self::ProjectElsewhere { .. } => "move the agent there, or take the project from that room",
            Self::TasksOff => {
                "ask the Human to connect Plane in the settings, and to turn tasks on for the room"
            }
            Self::NoProject => {
                "give an agent one in the settings, or with `murmur room project <agent>`"
            }
            Self::TaskUnknown(_) => "`murmur tasks` lists them",
            Self::TaskNotAllowed { who: [], .. } => "look at the state of the task first",
            Self::TaskNotAllowed { .. } => "leave it to them, or send them a message",
            Self::TaskForm(_) => {
                "write what somebody can do afterwards, why, and how one can tell; or say that \
                 you are sure"
            }
            Self::TaskAlike(_) => "use one of these, or say that you are sure",
            Self::TaskBusy(_) => "finish that one first, or give this one to somebody else",
            Self::TaskChanged(_) => "read the task again, and decide then",
            Self::TaskOwnWork => "ask the lead to name another reviewer",
            Self::Held(held) => return held.fix(),
            Self::Limit(problem) => problem.fix(),
            Self::Gate(_) => "look at the checks of the task with `murmur tasks show`, or finish it yourself",
            Self::Pace(_) => "look at the phase with `murmur room pace`, and choose something else",
            Self::TaskWrongAgent { .. } => "choose another agent, or give this one the role and the project",
            Self::TaskTooMany(_) => "wait, or ask the Human to create it",
            Self::TaskPrivate(_) => "leave it out, or send it as a message to the agent",
            Self::PlaneNotConnected => {
                "connect one in the settings, or with `murmur plane connect`"
            }
            Self::PlaneProject(_) => "give the project to an agent, in the settings of the room",
            Self::PlaneNoKey => "turn on the machine on which you connected Plane, or type the key once on this one",
            Self::PlaneOtherAccount(_) => "make the key in Plane as that account, or connect this one as a further account",
            Self::PlaneAccountUnknown(_) => "`murmur plane accounts` shows them",
            Self::PlaneNameTaken(_) => "choose another name",
            Self::ProjectUsed { .. } => "give the agent another project first, or none",
            Self::PlaneState { .. } => {
                "the Human adds such a state to the project in Plane and refreshes the tasks here; \
                 then try again"
            }
            Self::PlaneOwnAccount(_) => {
                "make an account for murmur in Plane, or confirm that you want to use yours"
            }
            Self::Template(_) => "correct the file, or save it again from a room",
            Self::TemplateUnknown(_) => "`murmur room template` lists them",
            Self::TemplatesFull(_) => "delete one first",
            Self::TemplateBuiltIn(_) => "save your own under another name",
            Self::Versions { .. } => "update all machines with `murmur update --everywhere`",
            Self::NotRoomOwner => "ask them to do it",
            Self::OnlyHere(_) => "do it there, or set a PIN for the room first",
            Self::NotReleased(_) => {
                "install the same build there, or go back to the release on the others with `murmur \
                 update --rollback`"
            }
            Self::LogClosed => "ask the Human to read it, or to turn it on with `murmur logs --agents on`",
            Self::CalledMurmur { .. } => "give it another name; until then it works as before",
            Self::NameFreed { .. } => "there is nothing to do, unless you want another name for it",
        }
        .into()
    }
}
