use std::sync::Arc;

use crate::{
    Changes, Comment, Created, Cycle, EstimatePoint, External, History, Id, Label, Member, Module,
    NewModule, NewWorkItem, PlaneError, Project, Relation, RelationKind, Role, State, Watch,
    WorkItem, WorkItemChange, Written, changes, http::Http, v1,
};

/// What the key can do in one project.
///
/// A change is never sent twice. If its answer is lost, it is looked up in Plane,
/// and if that does not settle it, the call ends with [`PlaneError::Unsure`].
#[derive(Debug, Clone)]
pub struct InProject {
    pub(crate) http: Arc<Http>,
    pub(crate) slug: String,
    pub(crate) id: Id,
}

/// That somebody belongs to a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Membership {
    /// What [`InProject::remove_member`] needs. Plane tells it only when it adds
    /// somebody, so keep it; it is `None` if they were in the project already.
    pub id: Option<Id>,
    pub is_new: bool,
}

/// Reading.
impl InProject {
    pub fn id(&self) -> Id {
        self.id
    }

    /// The project itself.
    pub fn about(&self) -> Result<Project, PlaneError> {
        v1::lists::project(self)
    }

    /// The states of the project in their order.
    pub fn states(&self) -> Result<Vec<State>, PlaneError> {
        v1::lists::states(self)
    }

    pub fn labels(&self) -> Result<Vec<Label>, PlaneError> {
        v1::lists::labels(self)
    }

    /// The modules that are not archived.
    pub fn modules(&self) -> Result<Vec<Module>, PlaneError> {
        v1::lists::modules(self)
    }

    /// The scale for the size of work items, see [`Project::estimate`].
    pub fn estimate_points(&self, estimate: Id) -> Result<Vec<EstimatePoint>, PlaneError> {
        v1::lists::points(self, estimate)
    }

    /// The cycles that are not archived.
    pub fn cycles(&self) -> Result<Vec<Cycle>, PlaneError> {
        v1::lists::cycles(self)
    }

    /// The work items of a module. A work item itself does not tell its modules.
    pub fn module_items(&self, module: Id) -> Result<Vec<Id>, PlaneError> {
        v1::links::items(self, "modules", module)
    }

    /// The work items of a cycle. A work item itself does not tell its cycle.
    pub fn cycle_items(&self, cycle: Id) -> Result<Vec<Id>, PlaneError> {
        v1::links::items(self, "cycles", cycle)
    }

    /// Everybody in the project, including those who were removed.
    pub fn members(&self) -> Result<Vec<Member>, PlaneError> {
        v1::members::of_project(self)
    }

    /// A work item, unless it is archived or a draft.
    pub fn item(&self, id: Id) -> Result<WorkItem, PlaneError> {
        v1::items::get(self, id)
    }

    /// The comments on a work item, the oldest first.
    pub fn comments(&self, item: Id) -> Result<Vec<Comment>, PlaneError> {
        v1::comments::all(self, item)
    }

    /// The newest of what was done to a work item, without comments.
    pub fn history(&self, item: Id) -> Result<History, PlaneError> {
        v1::history::newest(self, item)
    }

    pub fn relations(&self, item: Id) -> Result<Vec<Relation>, PlaneError> {
        v1::links::relations(self, item)
    }

    /// What changed since the last look, for asking again and again. If nothing
    /// did, it takes one request with an answer of about 5 KB.
    ///
    /// `comments` says for which of the changed work items to read the comments,
    /// which takes a request for each. If this fails, nothing is lost: ask again
    /// with the same [`Watch`]. Keep [`Changes::watch`] only after everything in
    /// the answer was dealt with.
    pub fn changes(
        &self,
        watch: &Watch,
        comments: impl Fn(&WorkItem) -> bool,
    ) -> Result<Changes, PlaneError> {
        changes::look(self, watch, comments)
    }
}

/// Writing.
impl InProject {
    /// Creates a work item. If one with the same external ID is there already, also
    /// an archived one, that one is returned unchanged.
    ///
    /// Plane checks for the external ID just before it creates the work item, and
    /// nothing in its database forbids a second one. So two are still possible if
    /// two programs create the same one at the same moment, or if the work item was
    /// deleted in between. Let only one machine create the work items of a source.
    pub fn create_item(&self, new: &NewWorkItem) -> Result<Created<Written>, PlaneError> {
        v1::items::create(self, new)
    }

    /// Changes a work item. If two change the same property, the last one wins.
    pub fn change_item(&self, id: Id, change: &WorkItemChange) -> Result<Written, PlaneError> {
        v1::items::change(self, id, change)
    }

    /// Deletes a work item. Only whoever created it and admins may do so.
    pub fn delete_item(&self, id: Id) -> Result<(), PlaneError> {
        v1::items::delete(self, id)
    }

    /// Writes a comment in HTML. The external ID guards against a second one just as
    /// for work items; it has to be unique in the project.
    pub fn create_comment(
        &self,
        item: Id,
        html: &str,
        external: Option<&External>,
    ) -> Result<Created<Comment>, PlaneError> {
        v1::comments::create(self, item, html, external)
    }

    pub fn change_comment(&self, item: Id, id: Id, html: &str) -> Result<Comment, PlaneError> {
        v1::comments::change(self, item, id, html)
    }

    pub fn delete_comment(&self, item: Id, id: Id) -> Result<(), PlaneError> {
        v1::comments::delete(self, item, id)
    }

    /// Relates `item` to others. Two work items have at most one relation in each
    /// direction; if there is another one, it stays and this is
    /// [`PlaneError::Conflict`]. A relation can only be removed in Plane itself.
    pub fn relate(&self, item: Id, kind: RelationKind, others: &[Id]) -> Result<(), PlaneError> {
        v1::links::relate(self, item, kind, others)
    }

    /// Creates a module, or returns the one that has this external ID or name.
    pub fn create_module(&self, new: &NewModule) -> Result<Created<Module>, PlaneError> {
        v1::modules::create(self, new)
    }

    /// Says where a module is, such as [`Module::COMPLETED`].
    pub fn set_module_status(&self, module: Id, status: &str) -> Result<Module, PlaneError> {
        v1::modules::set_status(self, module, status)
    }

    /// Puts work items into a module. They stay in their other modules.
    pub fn add_to_module(&self, module: Id, items: &[Id]) -> Result<(), PlaneError> {
        v1::links::add_to_module(self, module, items)
    }

    pub fn remove_from_module(&self, module: Id, item: Id) -> Result<(), PlaneError> {
        v1::links::remove_from_module(self, module, item)
    }

    /// Creates a label, or returns the one that has this name. Plane guarantees that
    /// a name exists only once in a project. The color looks like `#3f76ff`.
    pub fn create_label(&self, name: &str, color: &str) -> Result<Created<Label>, PlaneError> {
        v1::labels::create(self, name, color)
    }

    pub fn change_label(&self, id: Id, name: &str, color: &str) -> Result<Label, PlaneError> {
        v1::labels::change(self, id, name, color)
    }

    pub fn delete_label(&self, id: Id) -> Result<(), PlaneError> {
        v1::labels::delete(self, id)
    }

    /// Adds somebody from the workspace to the project. Only its admins may do so.
    /// Whoever was removed before can only be brought back in Plane itself, and the
    /// role of a member can only be changed there.
    pub fn add_member(&self, user: Id, role: Role) -> Result<Membership, PlaneError> {
        v1::members::add(self, user, role)
    }

    /// Ends a membership that [`InProject::add_member`] began.
    pub fn remove_member(&self, membership: Id) -> Result<(), PlaneError> {
        v1::members::remove(self, membership)
    }
}
