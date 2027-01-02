//! What Plane did not take. Such an act never happened, so whoever did it has to
//! learn that, until they try it again or the Human puts it away.
//!
//! All of it follows from the log: the act, the report that it was refused, and
//! what came after. So every machine knows it, also after a restart.

use std::{collections::BTreeSet, mem::discriminant};

use murmur_core::Address;
use murmur_proto::{
    AgentRef, Author, EntryId, Mark, PlaneId, PlaneLack, Refused, TaskAct, TaskEntry, TaskId,
    TaskInfo, TaskState,
};

use super::{
    Acts, Board, id_at,
    state::{Fate, Fold},
    view::View,
};
use crate::{Engine, EngineError, members::Moment};

/// What murmur does by itself follows from the state of a task again and again. So
/// it waits this long before it tries the same once more.
const AGAIN_MILLIS: u64 = 60 * 60 * 1000;

#[derive(Debug, Clone)]
pub(super) struct Refusal {
    at: Moment,
    act: TaskAct,
    /// Why, as Plane or the machine that asks it said.
    why: String,
    by: Author,
    is_murmurs: bool,
}

/// One that somebody has to know of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unmet {
    /// The act that was refused.
    pub act: EntryId,
    pub task: TaskInfo,
    /// What did not happen, as a sentence of murmur.
    pub what: String,
    /// Why, as Plane said it. It is no word of murmur's.
    pub why: String,
    /// The agent that did it. `None` for the Human, and for one that left.
    pub by: Option<Address>,
    /// murmur did it by itself.
    pub is_murmurs: bool,
    /// The task itself was refused.
    pub is_unmade: bool,
}

/// What did not happen to the task.
fn participle(act: &TaskAct) -> &'static str {
    match act {
        TaskAct::New { .. } => "created",
        TaskAct::Edit { .. } => "written again",
        TaskAct::Give { .. } => "given to an agent",
        TaskAct::Begin { .. } => "begun",
        TaskAct::Finish { .. } => "sent to review",
        TaskAct::GiveBack { .. } => "given back",
        TaskAct::Accept { .. } => "finished",
        TaskAct::Proof { .. } => "reviewed",
        TaskAct::Wait { .. } => "marked as waiting",
        TaskAct::Stop { .. } => "taken back",
        TaskAct::Review { .. } => "given to a reviewer",
        TaskAct::Move { .. } => "moved",
        TaskAct::Cancel { .. } => "cancelled",
        TaskAct::Unclear { .. } => "marked as not clear",
        TaskAct::Allow { .. } => "allowed",
        TaskAct::Plan { .. } | TaskAct::Risk { .. } => "planned",
        TaskAct::Checked { .. } | TaskAct::Ran { .. } => "checked",
        TaskAct::Written { .. } => "marked as written",
        TaskAct::Gate { .. } => "given other checks",
        TaskAct::Time { .. } => "given another time",
        TaskAct::Priority { .. } => "given another priority",
        TaskAct::Follow { .. } => "moved along with its tasks",
        TaskAct::Comment { .. } => "commented",
        TaskAct::Propose { .. } => "proposed",
        TaskAct::Judge { .. } => "answered",
        TaskAct::Carried { .. } | TaskAct::PutAway { .. } => "changed",
    }
}

impl Refusal {
    fn id(&self) -> EntryId {
        id_at(self.at)
    }

    /// The same without the reason, for whoever must be able to tell whose it is.
    fn short(&self) -> String {
        format!("It could not be {} in Plane.", participle(&self.act))
    }

    fn what(&self) -> String {
        let why = self.why.trim().trim_end_matches('.');
        format!(
            "It could not be {} in Plane, since {why}.",
            participle(&self.act)
        )
    }

    fn is_yours(&self) -> bool {
        !self.is_murmurs && !matches!(self.by, Author::Agent(_))
    }
}

impl Board {
    fn refusal(&self, at: Moment, entry: &TaskEntry) -> Refusal {
        let said = self.carried.get(&id_at(at));
        let mut said = said.into_iter().flat_map(|said| said.values());
        let why = said.find_map(|(_, refused)| refused.clone());
        Refusal {
            at,
            act: entry.act.clone(),
            why: why.unwrap_or_default(),
            by: entry.by.clone(),
            is_murmurs: entry.murmur,
        }
    }

    /// What was refused of a task and still matters: nobody tried the same again, it
    /// did not come to the same state in another way, and nobody put it away.
    pub(super) fn refusals(&self, acts: &Acts<'_>, fold: &Fold, state: TaskState) -> Vec<Refusal> {
        let put_away = put_away(acts);
        let is_open = |(index, (at, entry, fate)): &(usize, &(Moment, &TaskEntry, Fate))| {
            let is_again = |(later, other, fate): &(Moment, &TaskEntry, Fate)| {
                discriminant(&other.act) == discriminant(&entry.act)
                    && (*fate == Fate::Refused || fold.counted.contains(&id_at(*later)))
            };
            let saw = entry.saw.unwrap_or(state);
            let to = entry.act.allowed(saw).map_or(saw, |(_, to)| to);
            *fate == Fate::Refused
                && !put_away.contains(&id_at(*at))
                && !acts[index + 1..].iter().any(is_again)
                && (to == saw || to != state)
                // What murmur does follows from the state, so it means nothing in
                // another one.
                && (!entry.murmur || saw == state)
        };
        let open = acts.iter().enumerate().filter(is_open);
        open.map(|(_, (at, entry, _))| self.refusal(*at, entry))
            .collect()
    }

    /// A task that Plane did not take is nowhere else, so it is shown until somebody
    /// puts it away. `None` for all others, `Some(None)` once that is done.
    pub(super) fn unmade(&self, acts: &Acts<'_>) -> Option<Option<(Fold, Refusal)>> {
        let mut acts_on_it = acts.iter();
        let (at, entry, _) = acts_on_it.find(|(_, entry, fate)| {
            matches!(entry.act, TaskAct::New { .. }) && *fate == Fate::Refused
        })?;
        let is_shown = !put_away(acts).contains(&id_at(*at));
        Some(is_shown.then(|| (Fold::unmade(*at, entry), self.refusal(*at, entry))))
    }

    /// What a project does not have in Plane, by the last list.
    pub(crate) fn plane_lack(&self, project: &PlaneId) -> Option<&PlaneLack> {
        let list = self.coming.as_ref().or(self.plane.as_ref())?;
        list.lacks.iter().find(|lack| lack.project == *project)
    }

    /// The first of these states that a project in Plane has no place for.
    fn lack(&self, view: &View<'_>, states: &[TaskState]) -> Option<(&PlaneLack, TaskState)> {
        let project = match &view.id {
            TaskId::Plane { project, .. } => project,
            TaskId::New(_) => view.fold.project.as_ref()?,
        };
        let lack = self.plane_lack(project)?;
        let mut missing = states.iter().filter(|state| lack.states.contains(state));
        missing.next().map(|state| (lack, *state))
    }
}

fn put_away(acts: &Acts<'_>) -> BTreeSet<EntryId> {
    let read = acts.iter().filter_map(|(_, entry, _)| match &entry.act {
        TaskAct::PutAway { acts, .. } if !matches!(entry.by, Author::Agent(_)) => Some(acts),
        _ => None,
    });
    read.flatten().copied().collect()
}

impl View<'_> {
    pub(super) fn marks(&self, address: impl Fn(&AgentRef) -> Option<Address>) -> Vec<Mark> {
        let is_shown = |one: &&Refusal| self.is_shown(one);
        let refusals = self.refusals.iter().filter(is_shown);
        let mark = |one: &Refusal| Mark::Refused {
            what: one.what(),
            by: one.agent().as_ref().and_then(&address),
            yours: one.is_yours(),
            unmade: self.is_unmade,
        };
        refusals.map(mark).collect()
    }

    /// An agent is told of its own. The Human needs them only of what goes on.
    fn is_shown(&self, one: &Refusal) -> bool {
        self.state.is_open() || self.is_unmade || one.is_yours()
    }

    /// Fills in what the Human puts away.
    pub(super) fn put_away(&self, entry: &mut TaskEntry) -> Result<(), EngineError> {
        let TaskAct::PutAway { acts, .. } = &mut entry.act else {
            return Err(EngineError::Internal);
        };
        *acts = self.refusals.iter().map(Refusal::id).collect();
        if acts.is_empty() {
            let nothing = "nothing of it is left to put away".to_owned();
            return Err(Refused::TaskChanged(nothing).into());
        }
        Ok(())
    }
}

impl Refusal {
    fn agent(&self) -> Option<AgentRef> {
        match &self.by {
            Author::Agent(agent) if !self.is_murmurs => Some(AgentRef {
                machine: self.at.1,
                agent: agent.clone(),
            }),
            _ => None,
        }
    }
}

impl Engine {
    /// Refuses at once what Plane would never take.
    pub(super) fn check_plane(
        &self,
        view: &View<'_>,
        entry: &TaskEntry,
        now: u64,
    ) -> Result<(), Refused> {
        let to = entry.act.allowed(view.state).map(|(_, to)| to);
        let states: Vec<_> = match &entry.act {
            // Its worker begins it next, and then it is too late to say so.
            TaskAct::Give { .. } => vec![TaskState::InWork],
            _ => to.filter(|to| *to != view.state).into_iter().collect(),
        };
        if let Some((lack, state)) = self.board.lack(view, &states) {
            let project = lack.name.clone();
            return Err(Refused::PlaneState { project, state });
        }
        let is_same = |one: &&Refusal| {
            one.is_murmurs
                && discriminant(&one.act) == discriminant(&entry.act)
                && one.at.0.millis.saturating_add(AGAIN_MILLIS) > now
        };
        // Begin comes with a message, and not again and again.
        let is_asked = !entry.murmur || matches!(entry.act, TaskAct::Begin { .. });
        match view.refusals.iter().find(is_same).filter(|_| !is_asked) {
            Some(one) => Err(Refused::TaskChanged(one.why.clone())),
            None => Ok(()),
        }
    }

    /// Everything that Plane refused and that still matters.
    pub fn unmet(&self) -> Vec<Unmet> {
        let views = self.board.views();
        let refused = views.iter().filter(|view| !view.refusals.is_empty());
        let mut all = Vec::new();
        for view in refused {
            let Some(task) = self.task(view, &views) else {
                continue;
            };
            all.extend(view.refusals.iter().map(|one| {
                Unmet {
                    act: one.id(),
                    task: task.info.clone(),
                    what: one.short(),
                    why: one.why.clone(),
                    by: one
                        .agent()
                        .and_then(|agent| self.present_address(&agent, one.at)),
                    is_murmurs: one.is_murmurs,
                    is_unmade: view.is_unmade,
                }
            }));
        }
        all
    }

    /// An agent as it is called now.
    fn present_address(&self, agent: &AgentRef, at: Moment) -> Option<Address> {
        self.address_of(&self.board.people.present(agent, at))
    }
}
