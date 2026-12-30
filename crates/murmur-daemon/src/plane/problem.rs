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
    /// The key is for this Plane, and the Human allowed another one, or none.
    Other(String),
    /// Machines that had the key and were removed from the room.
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
            Self::Out(name) => write!(f, "murmur's account is not in the project {name}"),
            Self::Guest(name) => write!(f, "murmur's account is only a guest in {name}"),
            Self::NoProjects => f.write_str("this key opens no project where murmur could work"),
            Self::Wide(names) => write!(f, "the key also opens {}", some(names)),
            Self::Open(names) => write!(f, "everybody in the workspace sees {}", some(names)),
            Self::Other(address) => write!(
                f,
                "the key is for {address}, and this room has another Plane"
            ),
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
            Self::Other(_) => "plane.other",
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
                "agents reach only the projects that you gave them, but whoever gets hold of the key \
                 reaches them all"
            }
            Self::Open(_) => {
                "these projects are public there; murmur's account can see that they exist, and \
                 join them in Plane's own pages"
            }
            Self::Other(_) => {
                "you allowed another Plane for this room since the key was typed, and murmur \
                 never sends a key to an address that it was not typed for"
            }
            Self::Lost(_) => "it was removed from the room, and may still have it",
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::Gone(_) => {
                "take the project from its agents, or add murmur's account to it in Plane"
            }
            Self::Archived(_) => "restore it in Plane, or take it from its agents",
            Self::Out(_) | Self::NoProjects => {
                "add murmur's account in Plane, in the project's settings under Members, as Member"
            }
            Self::Guest(_) => "make it a Member in the project's settings, under Members",
            Self::Wide(_) => {
                "take murmur's account out of the projects that agents do not need, or use an \
                 account of its own"
            }
            Self::Open(_) => {
                "make projects that agents have no business in private, in their settings in Plane"
            }
            Self::Other(_) => "connect the room again, with a key for its Plane",
            Self::Lost(_) => {
                "make a new key in Plane, delete the old one there, and connect again with the new \
                 one"
            }
        }
        .into()
    }
}
