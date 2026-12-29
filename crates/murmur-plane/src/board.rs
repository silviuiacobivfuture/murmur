//! All that murmur does to tasks in Plane, behind one trait. It reaches only the
//! projects that the Human gave to teams, however wide the key opens, and has no
//! way to delete anything. [`PlaneBoard`] is the real one; `FalseBoard` is for
//! tests of other crates.

#[cfg(any(test, feature = "false-board"))]
mod fake;

use std::{collections::BTreeSet, fmt};

use crate::{
    Changes, Comment, Created, External, Id, InProject, InWorkspace, Label, Member, Module,
    NewWorkItem, PlaneError, State, Watch, WorkItem, WorkItemChange, Written,
};

#[cfg(any(test, feature = "false-board"))]
pub use fake::FalseBoard;

/// All calls block, and answer with [`BoardError::NotAllowed`] before anything is
/// sent if the project is not one of those of the teams.
pub trait Board: Send + Sync {
    /// The names that work items refer to by ID. One request for each list.
    fn lists(&self, project: Id) -> Result<Lists, BoardError>;

    /// See [`InProject::changes`], without comments.
    fn changes(&self, project: Id, since: &Watch) -> Result<Changes, BoardError>;

    fn item(&self, project: Id, item: Id) -> Result<WorkItem, BoardError>;

    /// The external ID is needed, so that a repeated attempt makes no second one.
    fn create(&self, project: Id, new: &NewWorkItem) -> Result<Created<Written>, BoardError>;

    /// Writes only if the work item still is as `expected`, see [`differs`]. Plane
    /// itself cannot check that. So it is read just before, and a change within
    /// the same moment can be lost.
    fn update(
        &self,
        project: Id,
        expected: &WorkItem,
        new: &WorkItemChange,
    ) -> Result<Written, BoardError>;

    fn comment(
        &self,
        project: Id,
        item: Id,
        html: &str,
        external: &External,
    ) -> Result<Created<Comment>, BoardError>;

    /// The label with this name, which is created if there is none.
    fn label(&self, project: Id, name: &str, color: &str) -> Result<Label, BoardError>;

    fn add_to_module(&self, project: Id, module: Id, item: Id) -> Result<(), BoardError>;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lists {
    pub states: Vec<State>,
    pub labels: Vec<Label>,
    pub modules: Vec<Module>,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardError {
    /// No team works in this project. Nothing was sent.
    NotAllowed(Id),
    /// Somebody changed the work item. Nothing was written.
    Changed {
        now: Box<WorkItem>,
        what: Vec<&'static str>,
    },
    Plane(PlaneError),
}

impl From<PlaneError> for BoardError {
    fn from(error: PlaneError) -> Self {
        Self::Plane(error)
    }
}

impl fmt::Display for BoardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAllowed(_) => f.write_str("no team works in this project"),
            Self::Changed { what, .. } => write!(f, "somebody changed the {}", what.join(", ")),
            Self::Plane(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BoardError {}

/// What of a work item is different, in words. Its priority, dates and module do
/// not count, since nothing that murmur does depends on them.
pub fn differs(expected: &WorkItem, now: &WorkItem) -> Vec<&'static str> {
    let is_same =
        |a: &[Id], b: &[Id]| a.iter().collect::<BTreeSet<_>>() == b.iter().collect::<BTreeSet<_>>();
    let all = [
        ("title", expected.title != now.title),
        ("text", expected.description != now.description),
        ("state", expected.state != now.state),
        ("labels", !is_same(&expected.labels, &now.labels)),
        ("people", !is_same(&expected.assignees, &now.assignees)),
        ("archive", expected.is_archived != now.is_archived),
    ];
    let changed = all.into_iter().filter(|(_, is_changed)| *is_changed);
    changed.map(|(name, _)| name).collect()
}

/// The one place that decides which projects can be reached.
#[derive(Debug, Clone, Default)]
struct Allowed(BTreeSet<Id>);

impl Allowed {
    fn check(&self, project: Id) -> Result<Id, BoardError> {
        match self.0.contains(&project) {
            true => Ok(project),
            false => Err(BoardError::NotAllowed(project)),
        }
    }
}

fn check_new(new: &NewWorkItem) -> Result<(), BoardError> {
    match new.external {
        Some(_) => Ok(()),
        None => Err(PlaneError::Input("a new work item needs an external ID").into()),
    }
}

pub struct PlaneBoard {
    workspace: InWorkspace,
    allowed: Allowed,
}

impl PlaneBoard {
    /// `projects` are those of the teams. Make a new board when they change.
    pub fn new(workspace: InWorkspace, projects: impl IntoIterator<Item = Id>) -> Self {
        Self {
            workspace,
            allowed: Allowed(projects.into_iter().collect()),
        }
    }

    fn at(&self, project: Id) -> Result<InProject, BoardError> {
        Ok(self.workspace.project(self.allowed.check(project)?))
    }
}

impl Board for PlaneBoard {
    fn lists(&self, project: Id) -> Result<Lists, BoardError> {
        let at = self.at(project)?;
        Ok(Lists {
            states: at.states()?,
            labels: at.labels()?,
            modules: at.modules()?,
            members: at.members()?,
        })
    }

    fn changes(&self, project: Id, since: &Watch) -> Result<Changes, BoardError> {
        Ok(self.at(project)?.changes(since, |_| false)?)
    }

    fn item(&self, project: Id, item: Id) -> Result<WorkItem, BoardError> {
        Ok(self.at(project)?.item(item)?)
    }

    fn create(&self, project: Id, new: &NewWorkItem) -> Result<Created<Written>, BoardError> {
        let at = self.at(project)?;
        check_new(new)?;
        Ok(at.create_item(new)?)
    }

    fn update(
        &self,
        project: Id,
        expected: &WorkItem,
        new: &WorkItemChange,
    ) -> Result<Written, BoardError> {
        let at = self.at(project)?;
        let now = at.item(expected.id)?;
        let what = differs(expected, &now);
        if !what.is_empty() {
            let now = now.into();
            return Err(BoardError::Changed { now, what });
        }
        Ok(at.change_item(expected.id, new)?)
    }

    fn comment(
        &self,
        project: Id,
        item: Id,
        html: &str,
        external: &External,
    ) -> Result<Created<Comment>, BoardError> {
        Ok(self
            .at(project)?
            .create_comment(item, html, Some(external))?)
    }

    fn label(&self, project: Id, name: &str, color: &str) -> Result<Label, BoardError> {
        Ok(self.at(project)?.create_label(name, color)?.value)
    }

    fn add_to_module(&self, project: Id, module: Id, item: Id) -> Result<(), BoardError> {
        Ok(self.at(project)?.add_to_module(module, &[item])?)
    }
}
