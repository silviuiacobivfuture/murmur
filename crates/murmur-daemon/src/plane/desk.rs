//! What one machine does in Plane, one step at a time. It blocks, so it
//! runs on a thread of its own, and knows nothing of the log or of other machines:
//! it gets orders, and says what came of them.
//!
//! Everything goes through `murmur_plane::Board`, which knows the projects of the
//! room and refuses all others before anything is sent.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use murmur_core::{Diagnostic, Label};
use murmur_plane::{
    Address, ApiKey, Board, BoardError, Id, InWorkspace, Limits, Plane, PlaneBoard, PlaneError,
};
use murmur_proto::{EntryId, Failure, PlaneKey, Task, TaskId};

use super::{
    goals::Goals,
    news::News,
    order::Orderly,
    orders::Orders,
    port::Given,
    problem::PlaneProblem,
    shelf::{self, Known, Shelf, task_id},
    story::Stories,
};
use crate::{PlaneTiming, hub::now};

/// What became of an act.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Done {
    pub(super) entry: EntryId,
    pub(super) task: Option<TaskId>,
    pub(super) refused: Option<String>,
}

#[derive(Debug, Default)]
pub(super) struct Step {
    pub(super) done: Option<Done>,
    /// Plane answered.
    pub(super) heard: bool,
    /// Something in the list of tasks may be new.
    pub(super) is_new: bool,
    /// When there is something to do again.
    pub(super) next: Duration,
}

pub(super) struct Desk {
    pub(super) timing: PlaneTiming,
    plane: Plane,
    pub(super) workspace: InWorkspace,
    pub(super) board: PlaneBoard,
    pub(super) given: Vec<Given>,
    pub(super) shelves: BTreeMap<Id, Shelf>,
    pub(super) known: Known,
    /// The start of the addresses of tasks in Plane.
    pub(super) root: String,
    /// Tasks that were made here, until the log says so.
    pub(super) made: BTreeMap<EntryId, (Id, Id)>,
    /// Tasks as murmur itself left them, which is no news.
    pub(super) own: BTreeMap<TaskId, Task>,
    pub(super) wishes: Vec<News>,
    /// Those that this machine will not forget. Only then their labels go.
    pub(super) kept: BTreeMap<TaskId, Vec<Label>>,
    /// How often the label of a task was put right within the hour. Another program
    /// may insist on its own.
    pub(super) repairs: BTreeMap<TaskId, (Instant, u32)>,
    /// When this machine wrote each task last, by the clock of Plane.
    pub(super) mine: BTreeMap<Id, i64>,
    /// Since when murmur's account has set a label that the log does not explain.
    pub(super) strange: BTreeMap<Id, Instant>,
    /// What murmur itself said last about a task. It can take one from an agent in two
    /// steps, for the same reason.
    pub(super) said: BTreeMap<Id, String>,
    /// Whether the Human wrote this text of a task, see `authors`.
    pub(super) judged: BTreeMap<Id, (String, bool)>,
    owes_authors: bool,
    pub(super) stories: Stories,
    pub(super) goals: Goals,
    pub(super) orderly: Orderly,
}

pub(super) fn plane(key: &PlaneKey, timing: &PlaneTiming) -> Result<Plane, PlaneError> {
    let limits = Limits {
        connect: Duration::from_secs(10).min(timing.answer),
        answer: timing.answer,
        // Better to come back later than to keep a thread.
        patience: Duration::from_secs(5),
        per_minute: timing.per_minute,
        ..Limits::default()
    };
    let address = Address::parse(&key.address)?;
    Plane::with(address, ApiKey::new(&key.key.0)?, None, limits)
}

impl Desk {
    pub(super) fn new(key: &PlaneKey, timing: PlaneTiming) -> Result<Self, PlaneError> {
        let plane = plane(key, &timing)?;
        let workspace = plane.workspace(&key.workspace)?;
        let person = |person: &Option<murmur_proto::PlanePerson>| {
            person.as_ref().and_then(|one| one.id.0.parse().ok())
        };
        let address = key.address.trim_end_matches('/');
        Ok(Self {
            timing,
            plane,
            board: PlaneBoard::new(workspace.clone(), []),
            workspace,
            given: Vec::new(),
            shelves: BTreeMap::new(),
            known: Known {
                you: person(&key.you),
                account: person(&key.account),
            },
            root: format!("{address}/{}", key.workspace),
            made: BTreeMap::new(),
            own: BTreeMap::new(),
            wishes: Vec::new(),
            kept: BTreeMap::new(),
            repairs: BTreeMap::new(),
            mine: BTreeMap::new(),
            strange: BTreeMap::new(),
            said: BTreeMap::new(),
            judged: BTreeMap::new(),
            owes_authors: false,
            stories: Stories::default(),
            goals: Goals::default(),
            orderly: Orderly::default(),
        })
    }

    /// The one place that says what can be reached: exactly the projects that the
    /// agents have now.
    fn follow(&mut self, given: &[Given]) {
        if self.given == given {
            return;
        }
        self.board = PlaneBoard::new(self.workspace.clone(), given.iter().map(|one| one.id));
        self.shelves
            .retain(|id, _| given.iter().any(|one| one.id == *id));
        for one in given {
            self.shelves.entry(one.id).or_default();
        }
        self.given = given.to_vec();
    }

    /// Does the next thing that is due. An error is about Plane as a whole; what is
    /// wrong with one project or one act does not hold up the others.
    pub(super) fn step(&mut self, orders: &Orders) -> Result<Step, PlaneError> {
        if orders.reads && self.owes_authors {
            self.find_authors(orders)?;
            self.owes_authors = false;
            return Ok(Step {
                heard: true,
                is_new: true,
                ..Step::default()
            });
        }
        let mut step = self.next_step(orders)?;
        // Nobody gets the new texts before that. What was done is told in any case, and the
        // next step tries again and says what is wrong with Plane.
        if step.is_new && orders.reads && self.find_authors(orders).is_err() {
            self.owes_authors = true;
            (step.is_new, step.next) = (false, Duration::ZERO);
        }
        Ok(step)
    }

    fn next_step(&mut self, orders: &Orders) -> Result<Step, PlaneError> {
        self.follow(&orders.given);
        if orders.share > 0 {
            self.plane.share(orders.share);
        }
        if !orders.reads {
            return self.only_write(orders);
        }
        if orders.at_once {
            for (id, shelf) in &mut self.shelves {
                shelf.looked = None;
                shelf.trouble = None;
                // Somebody may have added what the project lacks. Plane does not tell
                // that by itself.
                let given = self.given.iter().find(|given| given.id == *id);
                if given.is_some_and(|given| shelf.lack(given).is_some()) {
                    shelf.full = None;
                }
            }
        }
        if let Some(done) = self.carry_next(orders)? {
            return Ok(Step {
                done: Some(done),
                heard: true,
                is_new: true,
                next: Duration::ZERO,
            });
        }
        let now = Instant::now();
        let next = |shelf: &Shelf| shelf.due(now, orders.pause, &self.timing);
        let due = self.given.iter().filter_map(|given| {
            let wait = next(self.shelves.get(&given.id)?);
            Some((wait, given.id))
        });
        let due = due.min();
        if let Some((Duration::ZERO, id)) = due {
            let is_new = self.look(id, &orders.seen)?;
            return Ok(Step {
                heard: true,
                is_new,
                ..Step::default()
            });
        }
        if self.repair_next(orders)? || self.goals_next()? {
            return Ok(Step {
                heard: true,
                is_new: true,
                ..Step::default()
            });
        }
        if self.order_next()? || self.tell_next(orders)? {
            return Ok(Step {
                heard: true,
                ..Step::default()
            });
        }
        let next = due.map_or(orders.pause, |(wait, _)| wait);
        let waits = [self.order_due(), self.story_due(orders)];
        Ok(Step {
            next: waits.into_iter().flatten().min().unwrap_or(next).min(next),
            ..Step::default()
        })
    }

    /// Whether every project was read at least once, so that the list is whole, and it is
    /// known who wrote the new texts.
    pub(super) fn is_ready(&self) -> bool {
        let mut shelves = self.shelves.values();
        !self.owes_authors && shelves.all(|shelf| shelf.is_ready() || shelf.trouble.is_some())
    }

    pub(super) fn tasks(&self) -> Vec<Task> {
        let tasks = self.given.iter().filter_map(|given| {
            let shelf = self.shelves.get(&given.id)?;
            Some(shelf.tasks(given, self.known, &self.root))
        });
        tasks.flatten().collect()
    }

    /// What all projects have in common of what the log had when they were read.
    pub(super) fn seen(&self) -> Vec<EntryId> {
        let mut shelves = self.shelves.values().filter(|shelf| shelf.is_ready());
        let Some(first) = shelves.next() else {
            return Vec::new();
        };
        let mut all = first.seen.clone();
        for shelf in shelves {
            all.retain_mut(|one| {
                let same = shelf.seen.iter().find(|seen| seen.author == one.author);
                same.is_some_and(|seen| {
                    one.sequence = one.sequence.min(seen.sequence);
                    true
                })
            });
        }
        all
    }

    /// What this desk wrote is in its lists at once, not only after the next look.
    /// `told` is the entry that says so. Without this a list would seem to be older
    /// than it is, and what murmur did would look like a change by somebody in Plane,
    /// which takes the task away from its agent. A large project is read in parts, and
    /// each part has what was written before it, so the same is true of that list.
    ///
    /// Acts before `told` that were not carried out yet are not taken for written: for
    /// each act the engine looks for the entry that says so.
    pub(super) fn has_written(&mut self, told: EntryId) {
        for shelf in self.shelves.values_mut() {
            let reading = shelf.reading.iter_mut().flat_map(|one| &mut one.seen);
            let mut seen = shelf.seen.iter_mut().chain(reading);
            while let Some(seen) = seen.find(|seen| seen.author == told.author) {
                seen.sequence = seen.sequence.max(told.sequence);
            }
        }
    }

    pub(super) fn trouble(&self) -> Option<Failure> {
        let mut shelves = self.shelves.values();
        shelves.find_map(|shelf| shelf.trouble.clone())
    }

    /// What is wrong with a project, if it is that and not Plane or the key.
    pub(super) fn explain(&mut self, project: Id, error: PlaneError) -> Result<(), PlaneError> {
        // A strange answer can be about one project only, or be over in a moment.
        if matches!(
            error,
            PlaneError::Broken { .. } | PlaneError::TooLarge { .. }
        ) {
            self.set_trouble(project, Failure::from(&error), self.timing.longest_retry);
            return Ok(());
        }
        if !matches!(
            error,
            PlaneError::Forbidden { .. } | PlaneError::NotFound(_)
        ) {
            return Err(error);
        }
        let given = self.given.iter().find(|given| given.id == project);
        let name = given.map_or_else(String::new, |given| given.name.clone());
        let problem = match self.board.about(project) {
            Ok(about) if about.is_archived => PlaneProblem::Archived(name),
            Ok(about) if !about.is_member => PlaneProblem::Out(name),
            Ok(about) if about.role == Some(murmur_plane::Role::Guest) => PlaneProblem::Guest(name),
            Err(BoardError::Plane(PlaneError::NotFound(_))) => PlaneProblem::Gone(name),
            Err(BoardError::Plane(PlaneError::Forbidden { .. })) | Ok(_) => {
                self.set_trouble(project, Failure::from(&error), self.timing.full);
                return Ok(());
            }
            Err(BoardError::Plane(other)) => return Err(other),
            // The board refuses only what is on no shelf.
            Err(BoardError::NotAllowed(_) | BoardError::Changed { .. }) => return Ok(()),
        };
        self.set_trouble(project, Failure::from(&problem), self.timing.full);
        Ok(())
    }

    /// `pause`: whoever puts it right in Plane may forget to say so here.
    pub(super) fn set_trouble(&mut self, project: Id, failure: Failure, pause: Duration) {
        if let Some(shelf) = self.shelves.get_mut(&project) {
            shelf.trouble = Some(failure);
            shelf.pause = pause;
            shelf.reading = None;
            shelf.looked = Some(Instant::now());
        }
    }

    /// Plane has a newer one than the last look found. The next look tells everybody.
    pub(super) fn is_newer(&mut self, project: Id, item: murmur_plane::WorkItem) {
        if let Some(shelf) = self.shelves.get_mut(&project) {
            shelf.items.insert(item.id, item);
            shelf.looked = None;
        }
    }

    /// Remembers what murmur wrote, so that it is no news.
    pub(super) fn wrote(&mut self, project: Id, item: murmur_plane::WorkItem) {
        let Some(given) = self.given.iter().find(|given| given.id == project) else {
            return;
        };
        let Some(shelf) = self.shelves.get_mut(&project) else {
            return;
        };
        let id = item.id;
        self.mine.insert(id, item.updated.micros());
        self.strange.remove(&id);
        shelf.items.insert(id, item);
        if let (Some(lists), Some(item)) = (&shelf.lists, shelf.items.get(&id)) {
            let task = shelf.task(given, lists, item, self.known, &self.root);
            self.own.insert(task_id(project, id), task);
            if !Shelf::is_kept(given, lists, item, now()) {
                shelf.items.remove(&id);
            }
            shelf::trim(given, lists, &mut shelf.items);
        }
    }
}

/// The one text for each way in which Plane fails, also for those that a project
/// or an act ran into.
pub(super) fn failure(error: &BoardError, project: &str) -> Failure {
    match error {
        BoardError::Plane(error) => Failure::from(error),
        BoardError::NotAllowed(_) => {
            Failure::from(&murmur_proto::Refused::PlaneProject(project.into()))
        }
        BoardError::Changed { what, .. } => {
            let what = format!("somebody changed the {}", what.join(", "));
            Failure::from(&murmur_proto::Refused::TaskChanged(what))
        }
    }
}

/// Whether it is no use to try again before somebody did something.
pub(super) fn is_final(error: &PlaneError) -> bool {
    matches!(
        error.code(),
        "plane.key" | "plane.forbidden" | "plane.workspace" | "plane.key_form" | "plane.address"
    )
}
