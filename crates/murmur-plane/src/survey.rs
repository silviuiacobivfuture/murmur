//! What a key opens, for the Human who is about to give it to murmur. This looks
//! beyond the projects of the agents, so nothing that agents do may use it.

use crate::{Id, InWorkspace, Member, Plane, PlaneError, Project, Role, Server, State, StateGroup};

/// The states of so many projects are read, one request for each.
const STATES: usize = 10;

#[derive(Debug, Clone, PartialEq)]
pub struct Survey {
    pub server: Server,
    /// What the account may do in the workspace. `None` if that cannot be read,
    /// which is so for guests, or if no workspace was named.
    pub role: Option<Role>,
    /// Everybody in the workspace who is active and no bot.
    pub people: Vec<Member>,
    /// All that are not archived. Those that the account is no member of are open
    /// to everybody in the workspace.
    pub projects: Vec<Surveyed>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Surveyed {
    pub project: Project,
    /// Where work is under way, in their order. Empty for a project whose states
    /// were not read.
    pub started: Vec<State>,
}

impl Surveyed {
    /// Whether the account can change work items there.
    pub fn writes(&self) -> bool {
        // An older server does not tell the role.
        self.project.is_member && self.project.role.is_none_or(|role| role >= Role::Member)
    }

    /// Which state looks as if it stood for review.
    pub fn review(&self) -> Option<Id> {
        let words = [
            "review", "verific", "revizui", "prüf", "revis", "relect", "vérif",
        ];
        let is_review = |state: &&State| {
            let name = state.name.to_lowercase();
            words.iter().any(|word| name.contains(word))
        };
        self.started.iter().find(is_review).map(|state| state.id)
    }
}

impl Plane {
    /// Looks at the server, the account, and what it reaches in a workspace.
    /// `first` are the projects whose states matter most.
    pub fn survey(&self, workspace: Option<&str>, first: &[Id]) -> Result<Survey, PlaneError> {
        let server = self.check()?;
        let Some(name) = workspace else {
            return Ok(Survey {
                server,
                role: None,
                people: Vec::new(),
                projects: Vec::new(),
            });
        };
        let workspace = self.workspace(name)?;
        workspace.check()?;
        let mut people = match workspace.members() {
            // Only guests may not.
            Err(PlaneError::Forbidden { .. }) => Vec::new(),
            other => other?,
        };
        people.retain(|one| one.is_active && !one.is_bot);
        let own = people.iter().find(|one| one.user.id == server.me.id);
        Ok(Survey {
            role: own.map(|one| one.role),
            projects: projects(&workspace, first)?,
            people,
            server,
        })
    }
}

fn projects(workspace: &InWorkspace, first: &[Id]) -> Result<Vec<Surveyed>, PlaneError> {
    let mut all = workspace.projects()?;
    all.retain(|project| !project.is_archived);
    all.sort_by_key(|project| (!first.contains(&project.id), !project.is_member));
    let mut left = STATES;
    let read = all.into_iter().map(|project| {
        let mut started = Vec::new();
        if project.is_member && left > 0 {
            left -= 1;
            started = match workspace.project(project.id).states() {
                // It was deleted, or its member taken out, since the list was read.
                Err(PlaneError::Forbidden { .. } | PlaneError::NotFound(_)) => Vec::new(),
                other => other?,
            };
            started.retain(|state| state.group == StateGroup::Started);
        }
        Ok(Surveyed { project, started })
    });
    read.collect()
}
