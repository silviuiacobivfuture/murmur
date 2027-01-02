//! What each of them says.

use std::fmt;

use super::{Refused, who};

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotBuilt => f.write_str("this version of murmur cannot do that yet"),
            Self::ChangeUnknown => f.write_str("there is no such request"),
            Self::ChangeAnswered => f.write_str("this request was answered already"),
            Self::ChangeOutdated => f.write_str("the outcome is not the one you saw"),
            Self::ChangeUnreadable => f.write_str("a newer version of murmur made this request"),
            Self::ChangesFull(count) => write!(f, "{count} requests wait for the Human already"),
            Self::ChangeRepeated => f.write_str("the Human said no to this"),
            Self::TypedOver => f.write_str("this was typed more than an hour ago"),
            Self::TypedFull => f.write_str("too many commands were typed in Claude Code here"),
            Self::ChangeNeedsPin => f.write_str("this room has no PIN"),
            Self::ChangeByHand => f.write_str("only the Human can allow this"),
            Self::ChangeNothing => f.write_str("that is how it is already"),
            Self::RoomText { field, count, most } => {
                write!(
                    f,
                    "the text of \"{field}\" has {count} characters, not {most} at most"
                )
            }
            Self::RoomProjects(most) => write!(f, "a room has at most {most} projects"),
            Self::RoomNotReady(what) => write!(f, "the room has no {what} yet"),
            Self::ProjectInUse(task) => write!(f, "it still has the task {task}"),
            Self::ProjectElsewhere { project, room } => {
                write!(f, "the room {room} works in the project {project}")
            }
            Self::TasksOff => f.write_str("tasks are off"),
            Self::NoProject => f.write_str("no agent in this room has a project"),
            Self::TaskUnknown(task) => write!(f, "there is no task {task}"),
            Self::TaskNotAllowed { state, who: parts } => {
                let state = state.word();
                write!(f, "in the state \"{state}\", {} can do that", who(parts))
            }
            Self::TaskForm(problem) => write!(f, "the text of the task does not fit: {problem}"),
            Self::TaskAlike(keys) => write!(f, "there are similar tasks: {}", keys.join(", ")),
            Self::TaskBusy(task) => write!(f, "it works on {task} already"),
            Self::TaskChanged(what) => write!(f, "the task changed in the meantime: {what}"),
            Self::TaskOwnWork => f.write_str("whoever worked on a task cannot review it"),
            Self::Held(held) => held.fmt(f),
            Self::Limit(problem) => problem.fmt(f),
            Self::Gate(problem) => write!(f, "this check cannot be changed: {problem}"),
            Self::Pace(problem) => write!(f, "this is not possible: {problem}"),
            Self::TaskWrongAgent { agent, why } => write!(f, "{agent} cannot get it: {why}"),
            Self::TaskTooMany(most) => write!(f, "there were {most} new tasks within an hour"),
            Self::TaskPrivate(what) => write!(f, "the text has {what} in it"),
            Self::PlaneNotConnected => f.write_str("this room is not connected to Plane"),
            Self::PlaneProject(name) => write!(f, "no agent here works in the project {name}"),
            Self::PlaneNoKey => f.write_str("the key of Plane is not on this machine yet"),
            Self::PlaneOtherAccount(name) => {
                write!(f, "this is the key of {name}, another account")
            }
            Self::PlaneAccountUnknown(name) => write!(f, "there is no Plane account {name}"),
            Self::PlaneNameTaken(name) => write!(f, "another Plane account is called {name}"),
            Self::ProjectUsed { project, agent } => {
                write!(f, "{agent} works in the project {project}")
            }
            Self::PlaneOwnAccount(name) => write!(f, "this is the key of {name}, your own account"),
            Self::PlaneState { project, state } => {
                let word = state.word();
                write!(
                    f,
                    "the project {project} has no state for \"{word}\" in Plane"
                )
            }
            Self::Template(problem) => write!(f, "this template cannot be used: {problem}"),
            Self::TemplateUnknown(name) => write!(f, "there is no template {name}"),
            Self::TemplatesFull(most) => write!(f, "a room keeps at most {most} templates"),
            Self::TemplateBuiltIn(name) => write!(f, "the template {name} belongs to murmur"),
            Self::Versions {
                machine,
                theirs,
                ours,
            } => write!(
                f,
                "{machine} has murmur {theirs}, and this machine has {ours}"
            ),
            Self::NotRoomOwner => f.write_str("this room belongs to another Human"),
            Self::OnlyHere(machine) => {
                write!(f, "without a PIN, this is only possible on {machine}")
            }
            Self::NotReleased(version) => write!(f, "there is no release of murmur {version}"),
            Self::LogClosed => f.write_str("agents may not read the log"),
            Self::CalledMurmur { what, name } => {
                write!(f, "the {what} {name} has the name of murmur itself")
            }
            Self::NameFreed { old, new } => write!(f, "the agent {old} is called {new} now"),
        }
    }
}
