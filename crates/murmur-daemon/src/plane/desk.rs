//! The work of the machine that asks Plane, one step at a time. It blocks, so it
//! runs on a thread of its own, and knows nothing of the log or of other machines:
//! it gets orders, and says what came of them.
//!
//! Everything goes through `murmur_plane::Board`, which knows the projects of the
//! teams and refuses all others before anything is sent.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use murmur_core::{Diagnostic, Label};
use murmur_engine::text_mark;
use murmur_plane::{
    Address, ApiKey, Board, BoardError, Id, InWorkspace, Limits, Plane, PlaneBoard, PlaneError,
};
use murmur_proto::{AgentRef, EntryId, Failure, PlaneKey, Task, TaskEntry, TaskId};

use super::{
    labels,
    news::{Happened, News},
    port::Given,
    problem::PlaneProblem,
    shelf::{self, Known, Shelf, task_id},
};
use crate::{PlaneTiming, hub::now};

/// What the log wants at the moment.
#[derive(Debug, Clone, Default)]
pub(super) struct Orders {
    pub(super) given: Vec<Given>,
    pub(super) acts: Vec<(EntryId, TaskEntry)>,
    pub(super) workers: Option<BTreeMap<TaskId, AgentRef>>,
    /// The last entry of each machine that is here now.
    pub(super) seen: Vec<EntryId>,
    /// Between two looks at a project.
    pub(super) pause: Duration,
    /// Somebody pressed "Refresh".
    pub(super) at_once: bool,
}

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
    kept: BTreeMap<TaskId, Vec<Label>>,
    /// How often the label of a task was put right within the hour. Another program
    /// may insist on its own.
    repairs: BTreeMap<TaskId, (Instant, u32)>,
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

const REPAIRS: u32 = 3;

impl Desk {
    pub(super) fn new(key: &PlaneKey, timing: PlaneTiming) -> Result<Self, PlaneError> {
        let workspace = plane(key, &timing)?.workspace(&key.workspace)?;
        let person = |person: &Option<murmur_proto::PlanePerson>| {
            person.as_ref().and_then(|one| one.id.0.parse().ok())
        };
        let address = key.address.trim_end_matches('/');
        Ok(Self {
            timing,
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
        })
    }

    /// The one place that says what can be reached: exactly the projects that the
    /// teams have now.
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
        self.follow(&orders.given);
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
        if self.repair_next(orders)? {
            return Ok(Step {
                heard: true,
                is_new: true,
                ..Step::default()
            });
        }
        Ok(Step {
            next: due.map_or(orders.pause, |(wait, _)| wait),
            ..Step::default()
        })
    }

    /// Whether every project was read at least once, so that the list is whole.
    pub(super) fn is_ready(&self) -> bool {
        let mut shelves = self.shelves.values();
        shelves.all(|shelf| shelf.is_ready() || shelf.trouble.is_some())
    }

    /// Tasks that the Human changed last in Plane, each with its text. Plane says
    /// only who did so, and not what they changed. So if somebody else wrote the
    /// text just before that, between two looks, it passes for the Human's.
    pub(super) fn by_human(&self) -> Vec<(TaskId, String)> {
        let shelves = self.shelves.iter();
        let items = shelves.flat_map(|(project, shelf)| {
            let items = shelf.items.values().map(|item| (*project, item));
            items.filter(|(_, item)| self.known.you.is_some() && item.updated_by == self.known.you)
        });
        items
            .map(|(project, item)| {
                let text = text_mark(&item.title, &item.description.text);
                (task_id(project, item.id), text)
            })
            .collect()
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
    /// which takes the task away from its agent.
    pub(super) fn has_written(&mut self, told: EntryId) {
        for shelf in self.shelves.values_mut() {
            let mut seen = shelf.seen.iter_mut();
            if let Some(seen) = seen.find(|seen| seen.author == told.author) {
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

    /// Puts one label right, if one is wrong: whoever works on a task by the log has
    /// theirs there, and nobody else. One that somebody set is a wish, and is only
    /// taken away once that is stored: it is nowhere else.
    fn repair_next(&mut self, orders: &Orders) -> Result<bool, PlaneError> {
        let Some(workers) = &orders.workers else {
            return Ok(false);
        };
        let names = labels::names(workers.values());
        let now = Instant::now();
        let hour = Duration::from_secs(60 * 60);
        self.repairs
            .retain(|_, (since, _)| now.duration_since(*since) < hour);
        let mut wrong = None;
        for given in &self.given {
            let Some(shelf) = self.shelves.get(&given.id).filter(|one| one.is_ready()) else {
                continue;
            };
            let Some(lists) = &shelf.lists else { continue };
            for item in shelf.items.values() {
                let id = task_id(given.id, item.id);
                let has: Vec<_> = labels::of_agents(lists, item).collect();
                let wanted = workers.get(&id).and_then(|agent| names.get(agent));
                let is_right = match (wanted, has.as_slice()) {
                    (None, []) => true,
                    (Some(wanted), [one]) => one.name == *wanted,
                    _ => false,
                };
                // A task that ended keeps what it had. Nobody works on it.
                let is_open = shelf::state_of(given, lists, item).is_open();
                let tried = self.repairs.get(&id).map_or(0, |(_, count)| *count);
                if is_right || !is_open || tried >= REPAIRS {
                    continue;
                }
                let asked = has.iter().filter(|one| Some(&one.name) != wanted);
                let asked: Vec<_> = asked.filter_map(|one| labels::wish(one)).collect();
                if !asked.is_empty() && self.kept.get(&id) != Some(&asked) {
                    if self.wishes.iter().any(|wish| wish.task == id) {
                        continue;
                    }
                    self.wishes.push(News {
                        task: id,
                        key: format!("{}-{}", given.key, item.number),
                        what: asked.into_iter().map(Happened::Wish).collect(),
                    });
                    return Ok(true);
                }
                wrong = Some((given.id, item.id, id, wanted.cloned()));
                break;
            }
        }
        let Some((project, item, id, wanted)) = wrong else {
            return Ok(false);
        };
        self.repairs.entry(id.clone()).or_insert((now, 0)).1 += 1;
        self.set_label(project, item, wanted.as_deref())?;
        // Whoever sets the same one again wishes it again.
        self.kept.remove(&id);
        Ok(true)
    }

    /// Says that wishes are stored, so that their labels can go.
    pub(super) fn keep(&mut self, wishes: &[News]) {
        for wish in wishes {
            let agents = wish.what.iter().filter_map(|happened| match happened {
                Happened::Wish(agent) => Some(agent.clone()),
                _ => None,
            });
            self.kept.insert(wish.task.clone(), agents.collect());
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
