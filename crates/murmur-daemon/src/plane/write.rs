//! Carrying out in Plane what was done to a task.
//!
//! - Plane has no "only if unchanged". So a task is read again before each write,
//!   and if it is not as whoever did this saw it, nothing is written and Plane's
//!   version counts.
//! - Any answer can be lost, and another machine can do the same at any moment. So
//!   everything here can be done again: a new task and a comment carry an ID that
//!   follows from the entry, and a state that is reached already is not written.
//! - Only the fields in `murmur_proto::PlanePart` and comments are written, and the text
//!   of tasks that murmur created.

use murmur_engine::{task_text, text_mark};
use murmur_plane::{
    Board, BoardError, External, Id, NewWorkItem, PlaneError, WorkItem, WorkItemChange,
    text_to_html,
};
use murmur_proto::{EntryId, Failure, Refused, TaskAct, TaskEntry, TaskId, TaskState};

use super::{
    comment::comment,
    desk::{Desk, Done, failure},
    orders::Orders,
    shelf::{state_for, task_id},
};

/// How often to look again if somebody changes the task while it is written.
const TRIES: usize = 3;

/// Why an act ends without having been carried out.
pub(super) enum Stop {
    /// It never will be. This is why.
    Refused(String),
    /// Plane is not there, so it waits.
    Plane(PlaneError),
    /// Only this project cannot be used, so its acts wait.
    Project(PlaneError),
}

impl From<BoardError> for Stop {
    fn from(error: BoardError) -> Self {
        match error {
            BoardError::Plane(error) => match error {
                PlaneError::Forbidden { .. } | PlaneError::NotFound(_) => Self::Project(error),
                PlaneError::Rejected { .. }
                | PlaneError::Conflict(_)
                | PlaneError::Input(_)
                | PlaneError::Unsupported(_) => Self::Refused(error_text(&error)),
                other => Self::Plane(other),
            },
            other => Self::Refused(failure(&other, "").message),
        }
    }
}

fn error_text(error: &PlaneError) -> String {
    let failure = Failure::from(error);
    format!("{}: {}", failure.message, failure.why)
}

impl From<PlaneError> for Stop {
    fn from(error: PlaneError) -> Self {
        Self::from(BoardError::Plane(error))
    }
}

pub(super) fn changed(what: impl Into<String>) -> Stop {
    Stop::Refused(Refused::TaskChanged(what.into()).to_string())
}

/// The ID in Plane of what an entry makes. It tells nothing about the machine.
pub(super) fn external(entry: EntryId) -> External {
    let mut bytes = entry.author.0.to_vec();
    bytes.extend(entry.sequence.to_le_bytes());
    External {
        source: "murmur".into(),
        id: blake3::hash(&bytes).to_hex().to_string(),
    }
}

/// Whether an act is about the task that this entry made.
fn is_new(entry: &TaskEntry, made: EntryId) -> bool {
    entry.act.task() == Some(&TaskId::New(made))
}

impl Desk {
    /// Carries out the oldest act whose project can be used. `None` if there is none.
    pub(super) fn carry_next(&mut self, orders: &Orders) -> Result<Option<Done>, PlaneError> {
        for (index, (id, entry)) in orders.acts.iter().enumerate() {
            if orders.own.is_some() && (!orders.is_mine(*id) || orders.waits(index)) {
                continue;
            }
            let project = match self.place(&entry.act) {
                Some(Ok(project)) => project,
                // What makes this task waits itself, or was not read yet.
                None if !self.is_ready()
                    || orders.acts.iter().any(|(id, _)| is_new(entry, *id)) =>
                {
                    continue;
                }
                other => {
                    let missing = || Refused::TaskChanged("it is not in Plane".into()).to_string();
                    return Ok(Some(Done {
                        entry: *id,
                        task: None,
                        refused: Some(other.and_then(Result::err).unwrap_or_else(missing)),
                    }));
                }
            };
            // Until it was read once nothing can be compared.
            let can_write = self
                .shelves
                .get(&project)
                .is_some_and(|one| match orders.reads {
                    true => one.is_ready(),
                    false => one.lists.is_some() && one.trouble.is_none(),
                });
            if !can_write {
                continue;
            }
            let later: Vec<_> = orders.acts[index..].iter().collect();
            let refused = match self.carry(project, *id, entry, &later, orders) {
                Ok(task) => {
                    return Ok(Some(Done {
                        entry: *id,
                        task,
                        refused: None,
                    }));
                }
                Err(Stop::Refused(why)) => why,
                Err(Stop::Plane(error)) => return Err(error),
                Err(Stop::Project(error)) => {
                    let is_missing = matches!(error, PlaneError::NotFound(_));
                    self.explain(project, error)?;
                    let shelf = self.shelves.get_mut(&project);
                    match shelf {
                        // The project is fine, so it is only this task.
                        Some(shelf)
                            if is_missing
                                && shelf
                                    .trouble
                                    .as_ref()
                                    .is_some_and(|one| one.code == "plane.not_found") =>
                        {
                            shelf.trouble = None;
                            shelf.looked = None;
                            Refused::TaskChanged("it is not in Plane any more".into()).to_string()
                        }
                        _ => continue,
                    }
                }
            };
            return Ok(Some(Done {
                entry: *id,
                task: None,
                refused: Some(refused),
            }));
        }
        Ok(None)
    }

    /// The project that an act is about, or why there is none that it may reach.
    /// `None` if Plane does not have the task.
    pub(super) fn place(&self, act: &TaskAct) -> Option<Result<Id, String>> {
        let id = match act {
            TaskAct::New { project, .. } => {
                let mut own = self.given.iter();
                match project {
                    Some(wanted) => wanted.0.parse().ok(),
                    None => own
                        .next()
                        .filter(|_| own.next().is_none())
                        .map(|one| one.id),
                }
            }
            other => match other.task()? {
                TaskId::Plane { project, .. } => project.0.parse().ok(),
                TaskId::New(entry) => return self.find_new(*entry).map(|(project, _)| Ok(project)),
            },
        };
        match id.filter(|id| self.given.iter().any(|given| given.id == *id)) {
            Some(id) => Some(Ok(id)),
            None => Some(Err(Refused::PlaneProject("of this task".into()).to_string())),
        }
    }

    /// Whoever knows the ID that a new task will get can write one with it before. So
    /// only what murmur's account wrote is taken for murmur's own.
    fn is_by_us(&self, item: &WorkItem) -> bool {
        let account = self.known.account;
        account.is_none() || item.created_by.is_none_or(|by| Some(by) == account)
    }

    /// Whether the text is one that nobody here knows, and not written by murmur.
    pub(super) fn is_by_others(&self, item: &WorkItem, texts: &[String]) -> bool {
        let account = self.known.account;
        !texts.contains(&text_mark(&item.title, &item.description.text))
            // With one account it can be the Human or an agent of another room.
            && (account.is_none() || self.known.is_one() || item.updated_by != account)
    }

    pub(super) fn find_new(&self, entry: EntryId) -> Option<(Id, Id)> {
        if let Some(made) = self.made.get(&entry) {
            return Some(*made);
        }
        let wanted = external(entry);
        self.shelves.iter().find_map(|(project, shelf)| {
            let mut items = shelf.items.values();
            let found = items
                .find(|item| item.external.as_ref() == Some(&wanted) && self.is_by_us(item))?;
            Some((*project, found.id))
        })
    }

    fn carry(
        &mut self,
        project: Id,
        id: EntryId,
        entry: &TaskEntry,
        later: &[&(EntryId, TaskEntry)],
        orders: &Orders,
    ) -> Result<Option<TaskId>, Stop> {
        if let TaskAct::New {
            draft,
            module,
            later: is_later,
            ..
        } = &entry.act
        {
            let state = match is_later {
                true => TaskState::Later,
                false => TaskState::ToDo,
            };
            let new = NewWorkItem {
                title: draft.title.clone(),
                description: Some(text_to_html(&task_text(draft))),
                external: Some(external(id)),
                ..self.said_with(project, id, later)
            };
            let item = self.create(project, id, new, state)?;
            if let Some(module) = module {
                self.put_into(project, module.0.parse().ok(), item)?;
            }
            return Ok(Some(task_id(project, item)));
        }
        let item = match entry.act.task() {
            Some(TaskId::Plane { item, .. }) => item.0.parse().ok(),
            Some(TaskId::New(entry)) => self.find_new(*entry).map(|(_, item)| item),
            None => None,
        };
        let item = item.ok_or_else(|| changed("it is not in Plane any more"))?;
        // Its machine is gone, and perhaps did it just before. The comment comes last, so
        // then all is done, and the task may have gone on since.
        let is_others = orders.own.is_some_and(|own| own != id.author);
        if is_others
            && comment(entry).is_some()
            && self.board.has_comment(project, item, &external(id))?
        {
            return Ok(None);
        }
        self.write(project, item, entry, later, orders)?;
        if let TaskAct::Plan {
            after: Some(after), ..
        } = &entry.act
        {
            self.comes_after(project, item, after)?;
        }
        // The same reason again, right after the first one, is one that everybody read.
        let last = self.said.remove(&item);
        if let Some(text) = comment(entry) {
            if !entry.murmur || last.as_ref() != Some(&text) {
                let html = text_to_html(&text);
                self.board.comment(project, item, &html, &external(id))?;
            }
            if entry.murmur {
                self.said.insert(item, text);
            }
        }
        Ok(None)
    }

    fn create(
        &mut self,
        project: Id,
        entry: EntryId,
        new: NewWorkItem,
        state: TaskState,
    ) -> Result<Id, Stop> {
        let given = self.given.iter().find(|given| given.id == project);
        let lists = self
            .shelves
            .get(&project)
            .and_then(|one| one.lists.as_ref());
        // Without such a state Plane takes its own for new ones.
        let state = given
            .zip(lists)
            .and_then(|(given, lists)| state_for(given, lists, state));
        let new = NewWorkItem {
            state: state.map(|(id, _)| id),
            ..new
        };
        let made = self.board.create(project, &new)?.value.item;
        if !self.is_by_us(&made) {
            return Err(changed("somebody else has a task there with its ID"));
        }
        let id = made.id;
        self.made.insert(entry, (project, id));
        self.wrote(project, made);
        Ok(id)
    }

    /// One that does not exist is no reason to lose the task.
    fn put_into(&mut self, project: Id, module: Option<Id>, item: Id) -> Result<(), Stop> {
        let Some(shelf) = self.shelves.get(&project) else {
            return Ok(());
        };
        let modules = shelf.lists.iter().flat_map(|lists| &lists.modules);
        let known = modules.map(|one| one.id).find(|id| Some(*id) == module);
        if let Some(module) = known
            && shelf.modules.get(&item) != Some(&module)
        {
            self.board.add_to_module(project, module, &[item])?;
            self.put(project, module, &[item]);
        }
        Ok(())
    }

    /// Writes what an act changes of the work item itself.
    fn write(
        &mut self,
        project: Id,
        item: Id,
        entry: &TaskEntry,
        later: &[&(EntryId, TaskEntry)],
        orders: &Orders,
    ) -> Result<(), Stop> {
        // Whoever gives, finishes or accepts it did so for another text.
        let depends = matches!(
            entry.act,
            TaskAct::Edit { .. }
                | TaskAct::Give { .. }
                | TaskAct::Finish { .. }
                | TaskAct::Accept { .. }
        );
        let texts = orders.texts.get(&task_id(project, item));
        let rewritten = || changed("somebody wrote its text anew in Plane");
        for _ in 0..TRIES {
            let shelf = self.shelves.get(&project);
            let known = shelf.and_then(|shelf| shelf.items.get(&item));
            let is_known = known.is_some();
            let expected = match known {
                Some(known) => known.clone(),
                None => {
                    let found = self.board.item(project, item)?;
                    if depends && texts.is_some_and(|texts| self.is_by_others(&found, texts)) {
                        return Err(rewritten());
                    }
                    found
                }
            };
            self.knows_marks(project, &expected)?;
            let change = match self.change(project, &expected, entry, later, orders) {
                // Another own machine may have moved it since the last look.
                Err(Stop::Refused(why)) if is_known => {
                    let now = self.board.item(project, item)?;
                    (now.updated != expected.updated)
                        .then_some(())
                        .ok_or(Stop::Refused(why))?;
                    let is_text = texts.is_some_and(|texts| self.is_by_others(&now, texts));
                    self.is_newer(project, now);
                    if is_text && depends {
                        return Err(rewritten());
                    }
                    continue;
                }
                change => change?,
            };
            if change == WorkItemChange::default() {
                return Ok(());
            }
            match self.board.update(project, &expected, &change) {
                Ok(written) => {
                    self.wrote(project, written.item);
                    return Ok(());
                }
                Err(BoardError::Changed { now, what }) => {
                    let is_text = what.iter().any(|what| matches!(*what, "title" | "text"));
                    // Another machine of the Human may have written it.
                    let is_text =
                        is_text && texts.is_none_or(|texts| self.is_by_others(&now, texts));
                    self.is_newer(project, *now);
                    if is_text && depends {
                        return Err(rewritten());
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        Err(Stop::Plane(PlaneError::RateLimit { seconds: 5 }))
    }
}
