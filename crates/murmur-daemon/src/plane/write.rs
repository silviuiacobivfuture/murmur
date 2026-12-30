//! Carrying out in Plane what was done to a task.
//!
//! - Plane has no "only if unchanged". So a task is read again before each write,
//!   and if it is not as whoever did this saw it, nothing is written and Plane's
//!   version counts.
//! - Any answer can be lost, and another machine can take over at any moment. So
//!   everything here can be done again: a new task and a comment carry an ID that
//!   follows from the entry, and a state that is reached already is not written.
//! - Only the state, murmur's own labels and comments are written, and the text of
//!   tasks that murmur created.

use murmur_engine::task_text;
use murmur_plane::{
    Board, BoardError, External, Id, NewWorkItem, PlaneError, WorkItem, WorkItemChange,
    text_to_html,
};
use murmur_proto::{
    Author, EntryId, Failure, MAX_TASK_NOTE, Refused, TaskAct, TaskEntry, TaskId, TaskState,
};

use super::{
    desk::{Desk, Done, Orders, failure},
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

/// The task that an act is about. `None` for a new one.
pub(super) fn subject(act: &TaskAct) -> Option<&TaskId> {
    match act {
        TaskAct::Edit { task, .. }
        | TaskAct::Give { task, .. }
        | TaskAct::Begin { task }
        | TaskAct::Finish { task, .. }
        | TaskAct::GiveBack { task, .. }
        | TaskAct::Accept { task }
        | TaskAct::Wait { task, .. }
        | TaskAct::Stop { task, .. }
        | TaskAct::Review { task, .. }
        | TaskAct::Move { task, .. }
        | TaskAct::Cancel { task, .. }
        | TaskAct::Unclear { task, .. }
        | TaskAct::PutAway { task, .. }
        | TaskAct::Allow { task, .. } => Some(task),
        TaskAct::New { .. } | TaskAct::Carried { .. } => None,
    }
}

/// Whether an act is about the task that this entry made.
fn is_new(entry: &TaskEntry, made: EntryId) -> bool {
    subject(&entry.act) == Some(&TaskId::New(made))
}

/// What an act says to those who look in Plane, if anything.
fn comment(entry: &TaskEntry) -> Option<String> {
    let text = match &entry.act {
        TaskAct::Finish {
            result, checked, ..
        } => format!("{}\n\n{}", result.trim(), checked.trim()),
        TaskAct::GiveBack { missing: text, .. }
        | TaskAct::Wait { what: text, .. }
        | TaskAct::Stop { why: text, .. }
        | TaskAct::Move { why: text, .. }
        | TaskAct::Cancel { why: text, .. } => text.trim().into(),
        _ => return None,
    };
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    // Neither the Human nor a machine is named there.
    let text = match &entry.by {
        Author::Agent(agent) => format!("{agent}: {text}"),
        Author::Human | Author::Somebody => text.to_owned(),
    };
    Some(text.chars().take(MAX_TASK_NOTE).collect())
}

impl Desk {
    /// Carries out the oldest act whose project can be used. `None` if there is none.
    pub(super) fn carry_next(&mut self, orders: &Orders) -> Result<Option<Done>, PlaneError> {
        for (index, (id, entry)) in orders.acts.iter().enumerate() {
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
            if self.shelves.get(&project).is_none_or(|one| !one.is_ready()) {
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
    fn place(&self, act: &TaskAct) -> Option<Result<Id, String>> {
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
            other => match subject(other)? {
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

    fn find_new(&self, entry: EntryId) -> Option<(Id, Id)> {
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
            later,
            ..
        } = &entry.act
        {
            let state = match later {
                true => TaskState::Later,
                false => TaskState::ToDo,
            };
            let item = self.create(project, id, &draft.title, task_text(draft), state)?;
            if let Some(module) = module {
                self.put_into(project, module.0.parse().ok(), item)?;
            }
            return Ok(Some(task_id(project, item)));
        }
        let item = match subject(&entry.act) {
            Some(TaskId::Plane { item, .. }) => item.0.parse().ok(),
            Some(TaskId::New(entry)) => self.find_new(*entry).map(|(_, item)| item),
            None => None,
        };
        let item = item.ok_or_else(|| changed("it is not in Plane any more"))?;
        self.write(project, item, entry, later, orders)?;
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
        title: &str,
        text: String,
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
            title: title.into(),
            description: Some(text_to_html(&text)),
            state: state.map(|(id, _)| id),
            external: Some(external(entry)),
            ..NewWorkItem::default()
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
        let Some(shelf) = self.shelves.get_mut(&project) else {
            return Ok(());
        };
        let modules = shelf.lists.iter().flat_map(|lists| &lists.modules);
        let known = modules.map(|one| one.id).find(|id| Some(*id) == module);
        if let Some(module) = known
            && shelf.modules.get(&item) != Some(&module)
        {
            self.board.add_to_module(project, module, item)?;
            shelf.modules.insert(item, module);
            if let Some(item) = shelf.items.get(&item).cloned() {
                self.wrote(project, item);
            }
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
        for _ in 0..TRIES {
            let shelf = self.shelves.get(&project);
            let expected = match shelf.and_then(|shelf| shelf.items.get(&item)) {
                Some(known) => known.clone(),
                None => self.board.item(project, item)?,
            };
            let change = self.change(project, &expected, entry, later, orders)?;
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
                    if let Some(shelf) = self.shelves.get_mut(&project) {
                        shelf.items.insert(item, *now);
                        // The next look tells everybody.
                        shelf.looked = None;
                    }
                    // Whoever gives, finishes or accepts it did so for another text.
                    let depends = matches!(
                        entry.act,
                        TaskAct::Edit { .. }
                            | TaskAct::Give { .. }
                            | TaskAct::Finish { .. }
                            | TaskAct::Accept { .. }
                    );
                    if is_text && depends {
                        return Err(changed("somebody wrote its text anew in Plane"));
                    }
                }
                Err(error) => return Err(error.into()),
            }
        }
        // Somebody writes all the time. It goes on with the next look.
        Err(Stop::Plane(PlaneError::RateLimit { seconds: 5 }))
    }
}
