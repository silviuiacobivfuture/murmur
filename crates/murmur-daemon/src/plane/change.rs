//! What a change of a task means for its work item: the state, the labels, and the
//! text of what murmur created.

use murmur_engine::task_text;
use murmur_plane::{
    Board, BoardError, Change, Id, Lists, PlaneError, WorkItem, WorkItemChange, text_to_html,
};
use murmur_proto::{AgentRef, EntryId, Refused, TaskAct, TaskEntry, TaskId, TaskState};

use super::{
    desk::Desk,
    fields, labels,
    orders::Orders,
    shelf::{state_for, state_of},
    write::{Stop, changed},
};

/// Whoever gives, finishes or accepts a task did so for its text, and not for another one.
pub(super) fn needs_text(act: &TaskAct) -> bool {
    matches!(
        act,
        TaskAct::Edit { .. }
            | TaskAct::Give { .. }
            | TaskAct::Finish { .. }
            | TaskAct::Accept { .. }
    )
}

/// For what a project may not have. Nobody has to hear of it, and the act counts. Only if
/// Plane is not there it is tried again.
pub(super) fn softly<T>(result: Result<T, BoardError>) -> Result<Option<T>, PlaneError> {
    match result {
        Ok(done) => Ok(Some(done)),
        Err(BoardError::Plane(
            error @ (PlaneError::Unreachable { .. }
            | PlaneError::Timeout { .. }
            | PlaneError::RateLimit { .. }
            | PlaneError::WrongKey),
        )) => Err(error),
        Err(_) => Ok(None),
    }
}

impl Desk {
    pub(super) fn change(
        &mut self,
        project: Id,
        item: &WorkItem,
        entry: &TaskEntry,
        later: &[&(EntryId, TaskEntry)],
        orders: &Orders,
    ) -> Result<WorkItemChange, Stop> {
        let mut change = WorkItemChange::default();
        let given = self.given.iter().find(|given| given.id == project);
        let lists = self.shelves.get(&project).and_then(|one| one.lists.clone());
        let (Some(given), Some(mut lists)) = (given.cloned(), lists) else {
            return Err(BoardError::NotAllowed(project).into());
        };
        let is_now = state_of(&given, &lists, item);
        let saw = entry.saw.unwrap_or(is_now);
        let to = entry.act.allowed(saw).map(|(_, to)| to);
        let to = to.ok_or_else(|| changed("this is not possible any more"))?;
        let is_ahead = is_now != saw && is_reached(is_now, saw, to, entry, later);
        if is_now != saw && !is_ahead {
            return Err(changed(format!("it is in \"{}\" in Plane", is_now.word())));
        }
        if let TaskAct::Edit { draft, .. } = &entry.act {
            if item
                .external
                .as_ref()
                .is_none_or(|one| one.source != "murmur")
            {
                return Err(changed(
                    "somebody else wrote it, so only they change its text",
                ));
            }
            let html = text_to_html(&task_text(draft));
            if item.title != draft.title {
                change.title = Some(draft.title.clone());
            }
            if murmur_plane::html_to_text(&html) != item.description.text {
                change.description = Some(html);
            }
        }
        let mut review = None;
        let target = if is_ahead { is_now } else { to };
        let found = state_for(&given, &lists, target);
        if is_now != target {
            let (state, _) = found.ok_or_else(|| {
                let project = given.name.clone();
                let state = target;
                Stop::Refused(Refused::PlaneState { project, state }.to_string())
            })?;
            change.state = Some(state).filter(|id| Some(*id) != item.state);
        }
        if target == TaskState::Review && found.is_some_and(|(_, by_label)| by_label) {
            review = Some(self.label(project, labels::REVIEW, &mut lists)?);
        }
        let agent = match &entry.act {
            _ if is_ahead => self.keep_label(&lists, item),
            TaskAct::Give { to, .. } => {
                let name = self.label_name(to, orders);
                Some(self.label(project, &name, &mut lists)?)
            }
            TaskAct::Stop { .. } | TaskAct::Move { .. } => None,
            _ => self.keep_label(&lists, item),
        };
        let mut wanted = labels::wanted(&lists, item, agent, review);
        if let TaskAct::Plan { goal, part_of, .. } = &entry.act {
            if *goal {
                let label = self.label(project, labels::GOAL, &mut lists)?;
                wanted.extend((!wanted.contains(&label)).then_some(label));
            }
            let parent = part_of.as_ref().and_then(|goal| self.item_of(goal));
            let parent = parent.filter(|id| *id != item.id && item.parent != Some(*id));
            change.parent = parent.map_or(Change::Keep, Change::To);
        }
        fields::set(&mut change, item, &entry.act, &lists.points);
        if !labels::is_same(&wanted, &item.labels) {
            change.labels = Some(wanted);
        }
        Ok(change)
    }

    /// A change seems to be done already if the last look is from before the step that it
    /// undoes, and then nobody would write it. So this looks again if whoever acted saw
    /// another state, and says whether there is something newer.
    pub(super) fn was_old(
        &mut self,
        project: Id,
        known: &WorkItem,
        entry: &TaskEntry,
    ) -> Result<bool, BoardError> {
        let given = self.given.iter().find(|given| given.id == project);
        let lists = self
            .shelves
            .get(&project)
            .and_then(|one| one.lists.as_ref());
        let is_now = given
            .zip(lists)
            .map(|(given, lists)| state_of(given, lists, known));
        if entry.saw.is_none_or(|saw| is_now == Some(saw)) {
            return Ok(false);
        }
        let now = self.board.item(project, known.id)?;
        let was_old = now.updated != known.updated;
        self.is_newer(project, now);
        Ok(was_old)
    }

    pub(super) fn item_of(&self, task: &TaskId) -> Option<Id> {
        match task {
            TaskId::Plane { item, .. } => item.0.parse().ok(),
            TaskId::New(entry) => self.find_new(*entry).map(|(_, item)| item),
        }
    }

    /// The label that is there. `repair_next` looks whether it is the right one.
    fn keep_label(&self, lists: &Lists, item: &WorkItem) -> Option<Id> {
        labels::of_agents(lists, item).next().map(|label| label.id)
    }

    fn label_name(&self, agent: &AgentRef, orders: &Orders) -> String {
        let given = orders
            .acts
            .iter()
            .filter_map(|(_, entry)| match &entry.act {
                TaskAct::Give { to, .. } => Some(to),
                _ => None,
            });
        let workers = orders.workers.iter().flat_map(|all| all.values());
        let mut names = labels::names(given.chain(workers).chain([agent]));
        names.remove(agent).unwrap_or_default()
    }

    /// The label with this name, which is made if there is none.
    fn label(&mut self, project: Id, name: &str, lists: &mut Lists) -> Result<Id, BoardError> {
        if let Some(id) = labels::find(lists, name) {
            return Ok(id);
        }
        let made = self.board.label(project, name, labels::COLOR)?;
        let id = made.id;
        let shelf = self.shelves.get_mut(&project);
        for lists in shelf
            .and_then(|shelf| shelf.lists.as_mut())
            .into_iter()
            .chain([lists])
        {
            if lists.labels.iter().all(|one| one.id != id) {
                lists.labels.push(made.clone());
            }
        }
        Ok(id)
    }

    /// Gives a task exactly this label of an agent, or none. `false` if somebody
    /// changed it just now, so that it has to be looked at again.
    pub(super) fn set_label(
        &mut self,
        project: Id,
        item: Id,
        name: Option<&str>,
    ) -> Result<bool, PlaneError> {
        let result = self.try_label(project, item, name);
        match result {
            Ok(is_done) => Ok(is_done),
            Err(BoardError::Plane(error)) => {
                self.explain(project, error)?;
                Ok(false)
            }
            Err(BoardError::NotAllowed(_) | BoardError::Changed { .. }) => Ok(false),
        }
    }

    fn try_label(&mut self, project: Id, item: Id, name: Option<&str>) -> Result<bool, BoardError> {
        let shelf = self.shelves.get(&project);
        let shelf = shelf.ok_or(BoardError::NotAllowed(project))?;
        let known = shelf.lists.clone().zip(shelf.items.get(&item).cloned());
        let Some((mut lists, expected)) = known else {
            return Ok(false);
        };
        let agent = match name {
            Some(name) => Some(self.label(project, name, &mut lists)?),
            None => None,
        };
        let review = labels::find(&lists, labels::REVIEW);
        let review = review.filter(|id| expected.labels.contains(id));
        let change = WorkItemChange {
            labels: Some(labels::wanted(&lists, &expected, agent, review)),
            ..WorkItemChange::default()
        };
        match self.board.update(project, &expected, &change) {
            Ok(written) => {
                self.wrote(project, written.item);
                Ok(true)
            }
            Err(BoardError::Changed { now, .. }) => {
                if let Some(shelf) = self.shelves.get_mut(&project) {
                    shelf.items.insert(item, *now);
                    shelf.looked = None;
                }
                Ok(false)
            }
            Err(error) => Err(error),
        }
    }
}

/// Whether Plane is in the state that this act leads to, or a later one that still
/// waits: then they were written before, and only the report got lost, perhaps
/// together with the machine that wrote it.
fn is_reached(
    is_now: TaskState,
    saw: TaskState,
    to: TaskState,
    entry: &TaskEntry,
    later: &[&(EntryId, TaskEntry)],
) -> bool {
    if to == is_now {
        return true;
    }
    if to == saw && later.len() <= 1 {
        return false;
    }
    let mut state = to;
    let same = |other: &&&(EntryId, TaskEntry)| other.1.act.task() == entry.act.task();
    for (_, next) in later.iter().skip(1).filter(same) {
        if next.saw != Some(state) {
            return false;
        }
        match next.act.allowed(state) {
            Some((_, to)) => state = to,
            None => return false,
        }
        if state == is_now {
            return true;
        }
    }
    false
}
