//! What can be wrong with the connection to Plane that `PlaneError` does not know,
//! since it takes murmur's own rules to see it.

use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaneProblem {
    /// The project does not exist any more, or is private and the account is out.
    Gone(String),
    Archived(String),
    /// The account is no member of the project any more.
    Out(String),
    /// It is only a guest there.
    Guest(String),
    /// The key opens nothing where agents could work.
    NoProjects,
    /// It opens more than agents need.
    Wide(Vec<String>),
    /// Projects that everybody in the workspace sees.
    Open(Vec<String>),
    /// The room is connected, and its key did not get here yet. These had it.
    Away(Vec<String>),
    /// Machines that had the key and were removed since.
    Lost(Vec<String>),
}

/// The first few of a list, which can be long.
fn some(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let shown = names[..names.len().min(SHOWN)].join(", ");
    match names.len().saturating_sub(SHOWN) {
        0 => shown,
        more => format!("{shown} and {more} more"),
    }
}

impl fmt::Display for PlaneProblem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Gone(name) => write!(f, "Plane has no project {name} for murmur any more"),
            Self::Archived(name) => write!(f, "the project {name} is in Plane's archive"),
            Self::Out(name) => write!(f, "the account of the key is not in the project {name}"),
            Self::Guest(name) => write!(f, "the account of the key is only a guest in {name}"),
            Self::NoProjects => f.write_str("this key opens no project where murmur could work"),
            Self::Wide(names) => write!(f, "the key also opens {}", some(names)),
            Self::Open(names) => write!(f, "everybody in the workspace sees {}", some(names)),
            Self::Away(_) => f.write_str("the key of Plane is not on this machine yet"),
            Self::Lost(names) => write!(f, "{} had the key of Plane", some(names)),
        }
    }
}

impl std::error::Error for PlaneProblem {}

impl Diagnostic for PlaneProblem {
    fn code(&self) -> &'static str {
        match self {
            Self::Gone(_) => "plane.project_gone",
            Self::Archived(_) => "plane.project_archived",
            Self::Out(_) => "plane.project_left",
            Self::Guest(_) => "plane.project_guest",
            Self::NoProjects => "plane.no_projects",
            Self::Wide(_) => "plane.wide",
            Self::Open(_) => "plane.open_projects",
            Self::Away(_) => "plane.key_away",
            Self::Lost(_) => "plane.key_lost",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Gone(_) => "it was deleted, or it is private and the account was taken out of it",
            Self::Archived(_) => "nobody can change tasks there",
            Self::Out(_) => "only members see the tasks of a project",
            Self::Guest(_) => "a guest cannot change tasks",
            Self::NoProjects => "the account is in no project, or is only a guest",
            Self::Wide(_) => {
                "agents reach only the projects that you gave them, but everybody who gets the key reaches them all"
            }
            Self::Open(_) => {
                "these projects are public there; the account of the key can see that they exist, and can join them in Plane's own pages"
            }
            Self::Away(names) if names.is_empty() => {
                "the room is connected, and no machine that has the key was on yet"
            }
            Self::Away(names) => {
                return format!(
                    "until version 0.8 it was only on {}, and no such machine was on since the \
                     update",
                    some(names)
                );
            }
            Self::Lost(_) => {
                "a machine that is not yours any more may still have a copy, which murmur cannot \
                 take back: with it somebody can read and change your tasks"
            }
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Gone(_) => {
                "take the project from its agents, or add the account of the key to it in Plane"
            }
            Self::Archived(_) => "restore it in Plane, or take it from its agents",
            Self::Out(_) | Self::NoProjects => {
                "add the account of the key in Plane, in the project's settings under Members, as Member"
            }
            Self::Guest(_) => "make it a Member in the project's settings, under Members",
            Self::Wide(_) => {
                "take the account of the key out of the projects that agents do not need, or use an \
                 account only for murmur"
            }
            Self::Open(_) => {
                "if agents do not need a project, make it private in its settings in Plane"
            }
            Self::Away(_) => {
                "turn that machine on, and the key comes by itself; or type the key once here"
            }
            Self::Lost(_) => {
                "make a new key in Plane, delete the old one there, and connect again with the new \
                 one"
            }
        }
        .into()
    }
}
