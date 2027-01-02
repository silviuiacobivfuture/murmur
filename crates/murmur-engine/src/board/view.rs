//! Tasks as everybody sees them.

use std::collections::BTreeMap;

use murmur_proto::{
    AgentRef, EntryId, MAX_TASKS, Mark, PlaneId, SharedTasks, Task, TaskAct, TaskEntry, TaskId,
    TaskInfo, TaskProof, TaskState, TaskStep,
};

use super::{Acts, Board, Moment, id_at, refusals::Refusal, state::Fate, state::Fold};
use crate::{Engine, handover::short};

/// Acts on a closed task are kept for this long. A machine that was away for
/// longer may have only the first ones.
pub(super) const KEEP_MILLIS: u64 = 30 * 24 * 60 * 60 * 1000;

/// One task, from the log and from Plane.
pub(super) struct View<'a> {
    pub(super) id: TaskId,
    pub(super) fold: Fold,
    pub(super) state: TaskState,
    /// What Plane said last, if it lists it.
    pub(super) plane: Option<&'a Task>,
    /// What Plane called it, also after it is done.
    called: Option<&'a str>,
    /// Acts that count and are not in Plane, in order.
    pub(super) unsent: Vec<EntryId>,
    /// What Plane did not take of it, see `Board::refusals`.
    pub(super) refusals: Vec<Refusal>,
    /// Plane did not take the task itself.
    pub(super) is_unmade: bool,
    /// Somebody made it with murmur, and not in Plane.
    is_ours: bool,
}

pub(super) type Listed<'a> = BTreeMap<&'a TaskId, &'a Task>;

/// What a task is called that Plane has, until its list with the real key comes, as
/// after a restart.
fn stand_in(item: &PlaneId) -> String {
    item.0[..item.0.floor_char_boundary(8)].to_owned()
}

impl View<'_> {
    pub(super) fn key(&self) -> String {
        match (&self.plane, &self.id) {
            (Some(plane), _) => plane.info.key.clone(),
            (None, TaskId::New(entry)) => short(*entry),
            (None, TaskId::Plane { item, .. }) => self
                .called
                .map_or_else(|| stand_in(item), ToOwned::to_owned),
        }
    }

    /// Whether `key` stays what people call it.
    pub(super) fn has_key(&self) -> bool {
        self.plane.is_some() || self.called.is_some() || matches!(self.id, TaskId::New(_))
    }

    /// Whether somebody made it with murmur, and not in Plane.
    pub(super) fn is_ours(&self) -> bool {
        self.is_ours
    }

    pub(super) fn project(&self) -> Option<&PlaneId> {
        match &self.id {
            TaskId::Plane { project, .. } => Some(project),
            TaskId::New(_) => self.fold.project.as_ref(),
        }
    }

    /// Whether Plane has all that was done to it.
    pub(super) fn is_sent(&self) -> bool {
        self.unsent.is_empty()
    }

    /// Whether what was done to it must stay in the log.
    pub(super) fn is_needed(&self) -> bool {
        self.state.is_open() || !self.unsent.is_empty()
    }
}

impl Board {
    /// `None` if nothing about it counts here, or Plane does not have it any more.
    /// `listed` is what Plane said last, from `Board::listed`.
    pub(super) fn view<'a>(
        &'a self,
        id: &TaskId,
        acts: &Acts<'_>,
        listed: &Listed<'a>,
    ) -> Option<View<'a>> {
        if let Some(unmade) = self.unmade(acts) {
            return unmade.map(|(fold, refusal)| View {
                id: id.clone(),
                fold,
                state: TaskState::Cancelled,
                plane: None,
                called: None,
                unsent: Vec::new(),
                refusals: vec![refusal],
                is_unmade: true,
                is_ours: true,
            });
        }
        let list = self.plane.as_ref();
        let plane = listed.get(id).copied();
        let is_covered = |id| list.is_some_and(|list| self.is_covered(id, list));
        let last_covered = acts.iter().rposition(|(at, ..)| is_covered(id_at(*at)));
        let mut fold = Fold::default();
        // What was done after the list was made, as far as Plane shows it already.
        let later = last_covered.map_or(0, |index| index + 1);
        let meet = |fold: &mut Fold, plane: &Task| match self.is_ahead(fold, plane, &acts[later..])
        {
            true => fold.meet_text(plane),
            false => fold.meet(plane),
        };
        if let (Some(plane), None) = (plane, last_covered) {
            meet(&mut fold, plane);
        }
        for (index, (at, entry, fate)) in acts.iter().enumerate() {
            fold.take(*at, entry, *fate, &self.people);
            if let Some(plane) = plane.filter(|_| last_covered == Some(index)) {
                meet(&mut fold, plane);
            }
        }
        let state = fold.state?;
        let counted = acts
            .iter()
            .filter(|(at, ..)| fold.counted.contains(&id_at(*at)));
        let unsent = counted.filter(|(.., fate)| *fate == Fate::Unsent);
        let unsent: Vec<_> = unsent.map(|(at, ..)| id_at(*at)).collect();
        let is_gone = plane.is_none()
            && state.is_open()
            && list.is_some_and(|list| is_missing(list, id, acts, unsent.is_empty(), is_covered));
        if is_gone {
            return None;
        }
        Some(View {
            id: id.clone(),
            state,
            plane,
            called: self
                .keys
                .get(id)
                .map(String::as_str)
                .or_else(|| self.logged_key(acts)),
            unsent,
            refusals: self.refusals(acts, &fold, state),
            is_unmade: false,
            is_ours: acts
                .iter()
                .any(|(_, entry, _)| matches!(entry.act, TaskAct::New { .. })),
            fold,
        })
    }

    /// Whether the state in Plane is what a machine just wrote there. It does so by
    /// itself, and the one that reads can see it before it hears of that. Else this
    /// would look as if somebody had moved the task in Plane, and its agent would lose it.
    fn is_ahead(&self, fold: &Fold, plane: &Task, later: &[(Moment, &TaskEntry, Fate)]) -> bool {
        if fold.state.is_none() || fold.state == Some(plane.info.state) {
            return false;
        }
        let mut next = fold.clone();
        later.iter().any(|(at, entry, fate)| {
            next.take(*at, entry, *fate, &self.people);
            next.state == Some(plane.info.state)
        })
    }

    /// The tasks that Plane listed last, by their ID.
    pub(super) fn listed(&self) -> Listed<'_> {
        let mut listed = Listed::new();
        for task in self.plane.iter().flat_map(|list| &list.tasks) {
            if let Some(id) = &task.id {
                listed.entry(id).or_insert(task);
            }
        }
        listed
    }

    pub(super) fn views(&self) -> Vec<View<'_>> {
        let (groups, by_id) = (self.groups(), self.listed());
        let mut views: Vec<_> = groups
            .iter()
            .filter_map(|(id, acts)| self.view(id, acts, &by_id))
            .collect();
        let listed = self.plane.iter().flat_map(|list| &list.tasks);
        // Those that nobody did anything to with murmur.
        let others = listed.filter_map(|task| task.id.as_ref());
        let others = others.filter(|id| !groups.contains_key(id));
        views.extend(others.filter_map(|id| self.view(id, &Vec::new(), &by_id)));
        views
    }

    /// The key and the title of the task that each act was about, for those that counted.
    pub(crate) fn named_acts(&self) -> BTreeMap<EntryId, (String, String)> {
        let views = self.views();
        let named = views.iter().flat_map(|view| {
            let title = view.fold.title.clone();
            let acts = view.fold.counted.iter();
            acts.map(move |id| (*id, (view.key(), title.clone())))
        });
        named.collect()
    }
}

/// Whether Plane would list an open task if it still had it.
fn is_missing(
    list: &SharedTasks,
    id: &TaskId,
    acts: &Acts<'_>,
    is_sent: bool,
    is_covered: impl Fn(EntryId) -> bool,
) -> bool {
    if list.tasks.len() >= MAX_TASKS {
        return false;
    }
    let written = acts.iter().filter(|(.., fate)| *fate == Fate::Written);
    let is_known = matches!(id, TaskId::Plane { .. })
        && is_sent
        && written.clone().count() > 0
        && written.clone().all(|(at, ..)| is_covered(id_at(*at)));
    // What else became of it may have been deleted before this machine heard.
    let is_leftover = list.plane.at.is_some_and(|asked| {
        acts.iter()
            .all(|(at, ..)| at.0.millis.saturating_add(KEEP_MILLIS) <= asked)
    });
    is_known || is_leftover
}

impl Engine {
    /// All tasks that are known, by state. Those that wait are in the order of their turn,
    /// and then the longest waiting first.
    pub fn tasks(&self) -> Vec<Task> {
        let views = self.board.views();
        let tasks = views.iter().filter_map(|view| self.task(view, &views));
        let mut tasks: Vec<_> = tasks.collect();
        tasks.sort_by(|a, b| {
            let order = |task: &Task| {
                let info = &task.info;
                let turn = info.state.is_open().then(|| info.turn());
                (info.state, turn, info.since)
            };
            order(a)
                .cmp(&order(b))
                .then_with(|| a.info.key.cmp(&b.info.key))
        });
        tasks
    }

    /// The same task as it is called now. A new one gets an ID of Plane later.
    pub fn present_id(&self, task: &TaskId) -> TaskId {
        self.board.canonical(task)
    }

    /// What people type, such as SHOP-12, or what it was called before that was known.
    pub fn task_id(&self, key: &str) -> Option<TaskId> {
        let key = key.trim();
        let views = self.board.views();
        let found = views
            .iter()
            .find(|view| view.key().eq_ignore_ascii_case(key));
        if let Some(view) = found {
            return Some(view.id.clone());
        }
        let is_it = |view: &&View<'_>| match &view.id {
            TaskId::Plane { item, .. } => stand_in(item).eq_ignore_ascii_case(key),
            TaskId::New(_) => false,
        };
        let mut found = views.iter().filter(is_it);
        if let (Some(view), None) = (found.next(), found.next()) {
            return Some(view.id.clone());
        }
        let mut made = self
            .board
            .acts
            .iter()
            .filter(|(_, (_, entry))| matches!(entry.act, TaskAct::New { .. }));
        let (id, _) = made.find(|(id, _)| short(**id).eq_ignore_ascii_case(key))?;
        Some(self.board.canonical(&TaskId::New(*id)))
    }

    /// Acts that count and that the machine that asks Plane still has to carry
    /// out, oldest first. Each names its task as Plane does, once it has it.
    pub fn unsent(&self) -> Vec<(EntryId, TaskEntry)> {
        let mut unsent = Vec::new();
        for view in self.board.views() {
            for id in &view.unsent {
                if let Some((at, entry)) = self.board.acts.get(id) {
                    let mut entry = entry.clone();
                    if let Some(task) = entry.act.task_mut() {
                        *task = view.id.clone();
                    }
                    if let TaskAct::Plan { part_of, after, .. } = &mut entry.act {
                        for other in part_of.iter_mut().chain(after.iter_mut().flatten()) {
                            *other = self.board.canonical(other);
                        }
                    }
                    unsent.push((*at, *id, entry));
                }
            }
        }
        unsent.sort_unstable_by_key(|(at, ..)| *at);
        unsent
            .into_iter()
            .map(|(_, id, entry)| (id, entry))
            .collect()
    }

    /// `None` for one that no agent here has the project of.
    pub(super) fn task(&self, view: &View<'_>, all: &[View<'_>]) -> Option<Task> {
        let fold = &view.fold;
        let address = |agent: &Option<AgentRef>| agent.as_ref().and_then(|a| self.address_of(a));
        let steps = fold.steps.iter().map(|step| TaskStep {
            at: step.at,
            by: step.by.as_ref().and_then(|agent| self.address_of(agent)),
            part: step.part,
            state: step.state,
            note: step.note.clone(),
            what: step.did.words(|agent| self.address_of(agent)),
        });
        let mut marks = Vec::new();
        if view.state.is_open() {
            let waits = fold.waits.clone();
            marks.extend(waits.map(|what| Mark::Waits { what }));
            if self.is_foreign_task(view) {
                marks.push(Mark::Foreign);
                if fold.is_rewritten() {
                    marks.push(Mark::Rewritten);
                }
            }
            if self.needs_yes(fold) {
                marks.push(Mark::NeedsYes);
            }
        }
        marks.extend(view.marks(|agent| self.address_of(agent)));
        let plane = view.plane;
        // It waits since then, and not since the Human allowed it.
        let is_rewritten = marks.contains(&Mark::Rewritten);
        let changed = plane.filter(|_| is_rewritten).map(|task| task.info.since);
        Some(Task {
            info: TaskInfo {
                key: view.key(),
                title: fold.title.clone(),
                project: self.project_for(view)?.key,
                state: view.state,
                marks,
                worker: address(&fold.worker),
                reviewer: address(&fold.reviewer),
                since: fold.since.max(changed.unwrap_or(0)),
                sent: view.unsent.is_empty(),
                seen: fold.seen.clone(),
                place: self.place_of(view, all),
            },
            text: fold.text.clone(),
            written_by: plane.map_or_else(String::new, |task| task.written_by.clone()),
            module: plane.and_then(|task| task.module.clone()),
            url: plane.and_then(|task| task.url.clone()),
            result: fold.result.clone(),
            rounds: fold.rounds,
            steps: steps.collect(),
            id: Some(view.id.clone()),
            answers: Vec::new(),
            program: fold
                .program
                .clone()
                .filter(|_| view.state != TaskState::InWork),
            proof: TaskProof {
                points: match view.state {
                    // Of a closed one everybody may see why.
                    TaskState::Review | TaskState::Done => fold.proof().to_vec(),
                    _ => Vec::new(),
                },
            },
        })
    }

    /// Whether somebody else than the Human wrote it in Plane, and nobody allowed
    /// it yet as it is now. What Plane says about authors is no proof, so in doubt
    /// it is. Work that the Human never had to allow goes on, and work by a text
    /// that they allowed waits if somebody changed that.
    pub(super) fn is_foreign_task(&self, view: &View<'_>) -> bool {
        let Some(task) = view.plane.filter(|_| !view.is_ours) else {
            return false;
        };
        if self.rules_of(view).is_off() {
            return false;
        }
        let is_new = matches!(view.state, TaskState::Later | TaskState::ToDo);
        let fold = &view.fold;
        if fold.allowed.contains(&fold.seen) || !(is_new || fold.is_rewritten()) {
            return false;
        }
        if self.room_state().lead_begins {
            return false;
        }
        task.info.marks.contains(&Mark::Foreign)
    }
}
