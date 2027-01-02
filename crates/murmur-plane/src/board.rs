//! All that murmur does to tasks in Plane, behind one trait. It reaches only the
//! projects that the Human gave to agents, however wide the key opens, and has no
//! way to delete anything. [`PlaneBoard`] is the real one; `FalseBoard` is for
//! tests of other crates.

#[cfg(any(test, feature = "false-board"))]
mod fake;

use std::{collections::BTreeSet, fmt};

use crate::{
    Changes, Comment, Created, EstimatePoint, External, History, Id, InProject, InWorkspace, Label,
    Member, Module, NewModule, NewWorkItem, PlaneError, Project, Relation, RelationKind, State,
    Watch, WorkItem, WorkItemChange, Written,
};

#[cfg(any(test, feature = "false-board"))]
pub use fake::FalseBoard;

/// All calls block, and answer with [`BoardError::NotAllowed`] before anything is
/// sent if the project is not one of those of the agents.
pub trait Board: Send + Sync {
    /// The names that work items refer to by ID. One request for each list, and none for
    /// what the project has turned off.
    /// Without `all` only the states and the labels, which takes two requests.
    fn lists(&self, project: &Project, all: bool) -> Result<Lists, BoardError>;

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

    /// Whether the comment with this ID is there.
    fn has_comment(&self, project: Id, item: Id, external: &External) -> Result<bool, BoardError>;

    /// The label with this name, which is created if there is none.
    fn label(&self, project: Id, name: &str, color: &str) -> Result<Label, BoardError>;

    fn add_to_module(&self, project: Id, module: Id, items: &[Id]) -> Result<(), BoardError>;

    /// Changes a comment that [`Board::comment`] made.
    fn change_comment(
        &self,
        project: Id,
        item: Id,
        comment: Id,
        html: &str,
    ) -> Result<Comment, BoardError>;

    /// Who did what to a work item, the newest first. See [`InProject::history`].
    fn history(&self, project: Id, item: Id) -> Result<History, BoardError>;

    /// The module with this external ID or name, which is created if there is none.
    fn module(&self, project: Id, new: &NewModule) -> Result<Created<Module>, BoardError>;

    fn set_module_status(
        &self,
        project: Id,
        module: Id,
        status: &str,
    ) -> Result<Module, BoardError>;

    /// Says that `item` comes after the `first` ones. If two have another relation
    /// already, that one stays, and this is [`PlaneError::Conflict`].
    fn comes_after(&self, project: Id, item: Id, first: &[Id]) -> Result<(), BoardError>;

    /// All relations of a work item, also to other projects.
    fn relations(&self, project: Id, item: Id) -> Result<Vec<Relation>, BoardError>;

    /// The project itself, for finding out why the rest fails. One that was
    /// deleted, or is private and lost its member, is [`PlaneError::NotFound`].
    fn about(&self, project: Id) -> Result<Project, BoardError>;

    /// The work items of a module. Nothing else tells that one was put there.
    fn module_items(&self, project: Id, module: Id) -> Result<Vec<Id>, BoardError>;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lists {
    pub states: Vec<State>,
    pub labels: Vec<Label>,
    pub modules: Vec<Module>,
    pub members: Vec<Member>,
    /// The project has modules turned on.
    pub has_modules: bool,
    /// Empty if the project uses no estimates.
    pub points: Vec<EstimatePoint>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardError {
    /// No agent works in this project. Nothing was sent.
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
            Self::NotAllowed(_) => f.write_str("no agent works in this project"),
            Self::Changed { what, .. } => write!(f, "somebody changed the {}", what.join(", ")),
            Self::Plane(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for BoardError {}

/// What of a work item is different, in words. Its priority, dates, estimate and module do
/// not count, since no step of a task depends on them.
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

/// Refuses an answer about something else than was asked for. No Plane gives one,
/// but whatever is at the address might, and work of another project would reach
/// agents that must not see it.
fn asked(is_it: bool) -> Result<(), PlaneError> {
    match is_it {
        true => Ok(()),
        false => Err(PlaneError::Broken {
            reason: "it is about something else than was asked for".into(),
        }),
    }
}

fn check_new(new: &NewWorkItem) -> Result<(), BoardError> {
    match new.external {
        Some(_) => Ok(()),
        None => Err(PlaneError::Input("a new work item needs an external ID").into()),
    }
}

/// A server without this list, or that keeps it from the account, has no estimates for
/// murmur. That is no reason to leave out the rest.
fn points(at: &InProject, estimate: Id) -> Result<Vec<EstimatePoint>, PlaneError> {
    match at.estimate_points(estimate) {
        Err(PlaneError::NotFound(_) | PlaneError::Forbidden { .. }) => Ok(Vec::new()),
        other => other,
    }
}

pub struct PlaneBoard {
    workspace: InWorkspace,
    allowed: Allowed,
}

impl PlaneBoard {
    /// `projects` are those of the agents. Make a new board when they change.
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
    fn lists(&self, project: &Project, all: bool) -> Result<Lists, BoardError> {
        let at = self.at(project.id)?;
        Ok(Lists {
            states: at.states()?,
            labels: at.labels()?,
            modules: match project.has_modules && all {
                true => at.modules()?,
                false => Vec::new(),
            },
            members: match all {
                true => at.members()?,
                false => Vec::new(),
            },
            has_modules: project.has_modules,
            points: match project.estimate.filter(|_| all) {
                Some(estimate) => points(&at, estimate)?,
                None => Vec::new(),
            },
        })
    }

    fn changes(&self, project: Id, since: &Watch) -> Result<Changes, BoardError> {
        let changes = self.at(project)?.changes(since, |_| false)?;
        asked(changes.items.iter().all(|item| item.project == project))?;
        Ok(changes)
    }

    fn item(&self, project: Id, item: Id) -> Result<WorkItem, BoardError> {
        let found = self.at(project)?.item(item)?;
        asked(found.project == project && found.id == item)?;
        Ok(found)
    }

    fn create(&self, project: Id, new: &NewWorkItem) -> Result<Created<Written>, BoardError> {
        let at = self.at(project)?;
        check_new(new)?;
        let made = at.create_item(new)?;
        asked(made.value.item.project == project)?;
        Ok(made)
    }

    fn update(
        &self,
        project: Id,
        expected: &WorkItem,
        new: &WorkItemChange,
    ) -> Result<Written, BoardError> {
        let at = self.at(project)?;
        let now = self.item(project, expected.id)?;
        let what = differs(expected, &now);
        if !what.is_empty() {
            let now = now.into();
            return Err(BoardError::Changed { now, what });
        }
        let written = at.change_item(expected.id, new)?;
        let item = &written.item;
        asked(item.project == project && item.id == expected.id)?;
        Ok(written)
    }

    fn comment(
        &self,
        project: Id,
        item: Id,
        html: &str,
        external: &External,
    ) -> Result<Created<Comment>, BoardError> {
        let at = self.at(project)?;
        let made = at.create_comment(item, html, Some(external))?;
        asked(made.value.item == item)?;
        Ok(made)
    }

    fn change_comment(
        &self,
        project: Id,
        item: Id,
        comment: Id,
        html: &str,
    ) -> Result<Comment, BoardError> {
        let changed = self.at(project)?.change_comment(item, comment, html)?;
        asked(changed.item == item && changed.id == comment)?;
        Ok(changed)
    }

    fn history(&self, project: Id, item: Id) -> Result<History, BoardError> {
        Ok(self.at(project)?.history(item)?)
    }

    fn has_comment(&self, project: Id, item: Id, external: &External) -> Result<bool, BoardError> {
        let all = self.at(project)?.comments(item)?;
        Ok(all
            .iter()
            .any(|one| one.external.as_ref() == Some(external)))
    }

    fn label(&self, project: Id, name: &str, color: &str) -> Result<Label, BoardError> {
        Ok(self.at(project)?.create_label(name, color)?.value)
    }

    fn add_to_module(&self, project: Id, module: Id, items: &[Id]) -> Result<(), BoardError> {
        Ok(self.at(project)?.add_to_module(module, items)?)
    }

    fn module(&self, project: Id, new: &NewModule) -> Result<Created<Module>, BoardError> {
        Ok(self.at(project)?.create_module(new)?)
    }

    fn set_module_status(
        &self,
        project: Id,
        module: Id,
        status: &str,
    ) -> Result<Module, BoardError> {
        Ok(self.at(project)?.set_module_status(module, status)?)
    }

    fn comes_after(&self, project: Id, item: Id, first: &[Id]) -> Result<(), BoardError> {
        Ok(self
            .at(project)?
            .relate(item, RelationKind::BlockedBy, first)?)
    }

    fn relations(&self, project: Id, item: Id) -> Result<Vec<Relation>, BoardError> {
        Ok(self.at(project)?.relations(item)?)
    }

    fn about(&self, project: Id) -> Result<Project, BoardError> {
        let found = self.at(project)?.about()?;
        asked(found.id == project)?;
        Ok(found)
    }

    fn module_items(&self, project: Id, module: Id) -> Result<Vec<Id>, BoardError> {
        Ok(self.at(project)?.module_items(module)?)
    }
}
