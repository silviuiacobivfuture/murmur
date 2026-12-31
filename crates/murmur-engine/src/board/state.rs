//! What became of one task, from everything that was done to it.
//!
//! Every machine folds the same acts in the same order, so all come to the same
//! state, however the entries arrived. Whether somebody has a role or a project
//! is checked by the machine that writes, since those change later. What is
//! checked here again is what the log itself shows: who leads, works and reviews.

use std::collections::BTreeSet;

use murmur_proto::{
    AgentRef, Author, EntryId, PlaneId, REVIEW_ROUNDS, TaskAct, TaskDraft, TaskEntry, TaskPart,
    TaskState, TriedPoint,
};

use super::{
    people::People,
    plan::Plan,
    proof::paired,
    text::{Did, note, task_text, text_mark},
};
use crate::members::Moment;

/// What a task waits for that the Human did not understand.
pub(super) const CLEARER: &str = "a clearer text: ";

/// What the machine that asks Plane said about an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Fate {
    /// Nothing yet.
    Unsent,
    /// It is in Plane, so it counts, whatever else arrives here late.
    Written,
    /// Plane had changed, so it never happened.
    Refused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Step {
    pub(super) at: u64,
    /// `None` for what was done in Plane, by the Human here, or by murmur.
    pub(super) by: Option<AgentRef>,
    pub(super) part: TaskPart,
    pub(super) state: TaskState,
    pub(super) note: String,
    pub(super) did: Did,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Fold {
    /// `None` until something is known.
    pub(super) state: Option<TaskState>,
    /// The last act that counted.
    pub(super) last: Option<EntryId>,
    pub(super) counted: BTreeSet<EntryId>,
    pub(super) title: String,
    pub(super) text: String,
    pub(super) project: Option<PlaneId>,
    pub(super) worker: Option<AgentRef>,
    pub(super) reviewer: Option<AgentRef>,
    /// Everybody who ever began it.
    pub(super) worked: BTreeSet<AgentRef>,
    /// The acts with which they did.
    pub(super) begun: BTreeSet<EntryId>,
    pub(super) rounds: u8,
    pub(super) result: String,
    /// What its worker said about its own check.
    pub(super) checked: String,
    /// What its reviewer tried since it came into review, and for which text.
    pub(super) tried: Vec<TriedPoint>,
    pub(super) tried_for: Option<String>,
    pub(super) waits: Option<String>,
    /// The text it has now, as `text_mark` tells it.
    pub(super) seen: String,
    /// The Human let agents work by these texts, whoever wrote them.
    pub(super) allowed: BTreeSet<String>,
    /// The same for risky work, knowing what can go wrong.
    pub(super) cared: BTreeSet<String>,
    /// Goals, order, and what can go wrong.
    pub(super) plan: Plan,
    /// When somebody made it with murmur, as far as that is known.
    pub(super) made: Option<u64>,
    /// An agent created it, and may change its text and cancel it.
    pub(super) by_agent: bool,
    /// The last `Give`, which its message replies to.
    pub(super) given: Option<EntryId>,
    pub(super) steps: Vec<Step>,
    pub(super) since: u64,
    /// The last act that counted, in the order of all entries.
    pub(super) latest: Option<Moment>,
    /// When it was last opened again after it was done. Only for display, since some
    /// machines may have deleted what was before.
    pub(super) reopened: Option<u64>,
}

impl Fold {
    /// A task that Plane never took. It says what whoever made it wrote.
    pub(super) fn unmade(at: Moment, entry: &TaskEntry) -> Self {
        let mut fold = Self {
            state: Some(TaskState::Cancelled),
            since: at.0.millis,
            by_agent: matches!(entry.by, Author::Agent(_)),
            ..Self::default()
        };
        if let TaskAct::New { project, draft, .. } = &entry.act {
            fold.write(draft);
            fold.project.clone_from(project);
        }
        fold
    }

    /// Takes the next act in order. One that does not fit changes nothing.
    pub(super) fn take(&mut self, at: Moment, entry: &TaskEntry, fate: Fate, people: &People) {
        if fate == Fate::Refused || matches!(entry.act, TaskAct::PutAway { .. }) {
            return;
        }
        let id = EntryId {
            author: at.1,
            sequence: at.2,
        };
        let is_human = !entry.murmur && !matches!(entry.by, Author::Agent(_));
        let is_new = matches!(entry.act, TaskAct::New { .. });
        let from = match (self.state, entry.saw) {
            // The others need something to be done to.
            (None, None) if is_new => TaskState::ToDo,
            (None, None) => return,
            (Some(state), None) => state,
            (None, Some(saw)) => saw,
            (Some(state), Some(saw)) if state == saw => state,
            // Whoever did this knew the last act, so Plane moved it since.
            (Some(_), Some(saw)) if fate == Fate::Written || entry.after == self.last => {
                self.moved(saw, at.0.millis);
                saw
            }
            // Two at the same time: the Human wins.
            (Some(state), Some(_)) if is_human => state,
            _ => return,
        };
        let Some((who, to)) = entry.act.allowed(from) else {
            return;
        };
        let actor = match &entry.by {
            Author::Agent(agent) => Some(people.present(
                &AgentRef {
                    machine: at.1,
                    agent: agent.clone(),
                },
                at,
            )),
            Author::Human | Author::Somebody => None,
        };
        let parts = self.parts(at, entry, actor.as_ref(), people);
        let part = who.iter().find(|part| parts.contains(part)).copied();
        if fate != Fate::Written && (part.is_none() || !self.fits(entry, at, part, people)) {
            return;
        }
        let part = part.or(who.first().copied()).unwrap_or(TaskPart::Human);
        self.apply(id, at, entry, (from, to), people);
        self.state = Some(to);
        self.last = Some(id);
        self.counted.insert(id);
        self.since = at.0.millis;
        self.latest = Some(at);
        self.steps.push(Step {
            at: at.0.millis,
            by: actor,
            part: if entry.murmur { TaskPart::Murmur } else { part },
            state: to,
            note: note(&entry.act),
            did: Did::of(&entry.act),
        });
    }

    /// What whoever did this is to the task at that moment. `TaskEntry::murmur` is
    /// only a claim by the machine that wrote it, so it never adds anything here.
    fn parts(
        &self,
        at: Moment,
        entry: &TaskEntry,
        actor: Option<&AgentRef>,
        people: &People,
    ) -> Vec<TaskPart> {
        let Some(actor) = actor else {
            return vec![TaskPart::Human];
        };
        let mut parts = Vec::new();
        if people.lead_at(at).as_ref() == Some(actor) {
            parts.push(TaskPart::Lead);
        }
        let is_worker = self.worker.as_ref() == Some(actor);
        // Only the machine of its worker can know that a task reached it.
        if is_worker && matches!(entry.act, TaskAct::Begin { .. }) {
            parts.push(TaskPart::Murmur);
        }
        if entry.free {
            use TaskPart::{Lead, Murmur, Reviewer, Worker};
            parts.extend([Worker, Reviewer, Lead, Murmur]);
            return parts;
        }
        // What murmur does in the name of an agent is never its work or review.
        if !entry.murmur {
            if is_worker {
                parts.push(TaskPart::Worker);
            }
            if self.reviewer.as_ref() == Some(actor) {
                parts.push(TaskPart::Reviewer);
            }
        }
        parts
    }

    /// What the table cannot say, since it depends on the task's past.
    fn fits(&self, entry: &TaskEntry, at: Moment, part: Option<TaskPart>, people: &People) -> bool {
        let is_human = part == Some(TaskPart::Human);
        match &entry.act {
            TaskAct::Review { by, .. } => entry.free || !self.has_worked(&people.present(by, at)),
            TaskAct::Accept { .. } => {
                is_human
                    || entry.free
                    || (self.rounds < REVIEW_ROUNDS
                        && self
                            .reviewer
                            .as_ref()
                            .is_some_and(|one| !self.has_worked(one)))
            }
            TaskAct::GiveBack { .. } => {
                is_human
                    || entry.free
                    || self
                        .reviewer
                        .as_ref()
                        .is_some_and(|one| !self.has_worked(one))
            }
            TaskAct::Cancel { .. } | TaskAct::Edit { .. } => is_human || self.by_agent,
            TaskAct::Follow { .. } => self.plan.is_goal,
            TaskAct::Risk { risk, .. } => is_human || !self.plan.is_lowered_by(*risk),
            _ => true,
        }
    }

    /// Whether this is what the agent that has the task now was told last.
    pub(super) fn last_told(&self, act: EntryId) -> bool {
        self.last == Some(act) || self.given == Some(act)
    }

    pub(super) fn has_worked(&self, agent: &AgentRef) -> bool {
        self.worked.contains(agent) || self.worker.as_ref() == Some(agent)
    }

    fn apply(
        &mut self,
        id: EntryId,
        at: Moment,
        entry: &TaskEntry,
        (from, to): (TaskState, TaskState),
        people: &People,
    ) {
        if !from.is_open() && to.is_open() {
            self.reopen(from, at.0.millis);
        }
        let is_human = !entry.murmur && !matches!(entry.by, Author::Agent(_));
        // Anything but a remark about it ends what it waited for.
        let is_remark = matches!(
            entry.act,
            TaskAct::Review { .. }
                | TaskAct::Allow { .. }
                | TaskAct::Carried { .. }
                | TaskAct::Plan { .. }
                | TaskAct::Risk { .. }
        );
        if !is_remark {
            self.waits = None;
        }
        // Whoever looks at a finished one still sees why it is.
        if to != TaskState::Done && (to != TaskState::Review || from != to) {
            self.tried.clear();
        }
        match &entry.act {
            TaskAct::New { project, draft, .. } => {
                self.write(draft);
                self.project.clone_from(project);
                self.by_agent = matches!(entry.by, Author::Agent(_));
                self.made = Some(at.0.millis);
                self.care_for_own(is_human);
            }
            TaskAct::Edit { draft, .. } => {
                self.write(draft);
                self.care_for_own(is_human);
            }
            TaskAct::Give { to, .. } => {
                let worker = people.present(to, at);
                if self.reviewer.as_ref() == Some(&worker) {
                    self.reviewer = None;
                }
                self.worker = Some(worker);
                self.given = Some(id);
                self.allow(entry, is_human);
            }
            TaskAct::Begin { .. } => {
                self.worked.extend(self.worker.clone());
                self.begun.insert(id);
            }
            TaskAct::Finish {
                result, checked, ..
            } => {
                // The Human can finish what never was begun by murmur.
                self.worked.extend(self.worker.clone());
                checked.trim().clone_into(&mut self.checked);
                self.result = match checked.trim() {
                    "" => result.trim().to_owned(),
                    checked => format!("{}\n\nChecked: {checked}", result.trim()),
                };
            }
            TaskAct::GiveBack { .. } => self.rounds = self.rounds.saturating_add(1),
            TaskAct::Wait { what, .. } => {
                self.waits = Some(what.trim().to_owned()).filter(|what| !what.is_empty());
            }
            // An agent that is only away gets it back when it returns. From one that
            // will never return it is taken with a second one of these.
            TaskAct::Stop { .. } if entry.murmur && from == TaskState::InWork => {}
            TaskAct::Stop { .. } => {
                self.worker = None;
                self.given = None;
            }
            TaskAct::Review { by, .. } => self.reviewer = Some(people.present(by, at)),
            TaskAct::Move { to, .. } => {
                if *to == TaskState::Later {
                    self.worker = None;
                    self.given = None;
                }
            }
            TaskAct::Unclear { what, .. } => {
                self.waits = Some(format!("{CLEARER}{}", what.trim()));
            }
            TaskAct::Allow { .. } => self.allow(entry, true),
            TaskAct::Proof {
                tried,
                points,
                text,
                ..
            } => {
                self.tried = paired(tried, points);
                self.tried_for.clone_from(text);
            }
            TaskAct::Plan { .. } => self.plan.take(&entry.act),
            TaskAct::Risk { risk, .. } => {
                // What the Human allowed before, they allowed without knowing this.
                if !is_human && self.plan.risk != Some(*risk) && risk.is_risky() {
                    self.cared.clear();
                }
                self.plan.take(&entry.act);
                self.care_for_own(is_human);
            }
            TaskAct::Accept { .. }
            | TaskAct::Follow { .. }
            | TaskAct::Cancel { .. }
            | TaskAct::Carried { .. }
            | TaskAct::PutAway { .. } => {}
        }
    }

    fn write(&mut self, draft: &TaskDraft) {
        draft.title.trim().clone_into(&mut self.title);
        self.text = task_text(draft);
        self.seen = text_mark(&self.title, &self.text);
    }

    /// An entry that does not say for which text allows none.
    fn allow(&mut self, entry: &TaskEntry, is_human: bool) {
        let text = entry.text.clone().filter(|_| is_human);
        // Murmur repeats a yes for another text, but only one that there was.
        if !entry.murmur || self.cared.contains(&self.seen) {
            self.cared.extend(text.clone());
        }
        self.allowed.extend(text);
    }

    /// The Human knows what they wrote themselves.
    fn care_for_own(&mut self, is_human: bool) {
        self.cared.extend(is_human.then(|| self.seen.clone()));
    }

    /// Everybody who worked on it, or has it now.
    pub(super) fn workers(&self) -> impl Iterator<Item = &AgentRef> {
        self.worked.iter().chain(&self.worker)
    }

    /// What its reviewer tried, if the text is still the same.
    pub(super) fn proof(&self) -> &[TriedPoint] {
        match self.tried_for.as_ref() == Some(&self.seen) {
            true => &self.tried,
            false => &[],
        }
    }

    /// The Human allowed another text than it has now.
    pub(super) fn is_rewritten(&self) -> bool {
        !self.allowed.is_empty() && !self.allowed.contains(&self.seen)
    }
}
