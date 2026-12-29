//! What became of one task, from everything that was done to it.
//!
//! Every machine folds the same acts in the same order, so all come to the same
//! state, however the entries arrived. Whether somebody has a role or a project
//! is checked by the machine that writes, since those change later. What is
//! checked here again is what the log itself shows: who leads, works and reviews.

use std::collections::BTreeSet;

use murmur_core::Label;
use murmur_proto::{
    AgentRef, Author, EntryId, PlaneId, REVIEW_ROUNDS, Task, TaskAct, TaskDraft, TaskEntry,
    TaskPart, TaskState,
};

use super::people::People;
use crate::members::Moment;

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
    pub(super) team: Option<Label>,
    pub(super) project: Option<PlaneId>,
    pub(super) worker: Option<AgentRef>,
    pub(super) reviewer: Option<AgentRef>,
    /// Everybody who ever began it.
    pub(super) worked: BTreeSet<AgentRef>,
    /// The acts with which they did.
    pub(super) begun: BTreeSet<EntryId>,
    pub(super) rounds: u8,
    pub(super) result: String,
    pub(super) waits: Option<String>,
    /// The text it has now, as `text_mark` tells it.
    pub(super) seen: String,
    /// The Human let agents work by these texts, whoever wrote them.
    pub(super) allowed: BTreeSet<String>,
    /// An agent created it, and may change its text and cancel it.
    pub(super) by_agent: bool,
    /// The last `Give`, which its message replies to.
    pub(super) given: Option<EntryId>,
    pub(super) steps: Vec<Step>,
    pub(super) since: u64,
}

/// A task's text, as it is shown and as Plane gets it.
pub fn task_text(draft: &TaskDraft) -> String {
    let parts = [
        ("", &draft.why),
        ("Done when: ", &draft.done_when),
        ("Not part of it: ", &draft.not),
    ];
    let parts = parts.iter().filter(|(_, text)| !text.trim().is_empty());
    let parts: Vec<_> = parts
        .map(|(head, text)| format!("{head}{}", text.trim()))
        .collect();
    parts.join("\n\n")
}

/// Tells one text of a task from another, as people read it: how lines are broken
/// is no difference, since Plane does that anew.
pub fn text_mark(title: &str, text: &str) -> String {
    let mut hasher = blake3::Hasher::new();
    for part in [title, text] {
        for word in part.split_whitespace() {
            hasher.update(word.as_bytes());
            hasher.update(b" ");
        }
        hasher.update(b"\n");
    }
    let hash = hasher.finalize().to_hex();
    hash[..32].to_owned()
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
        if let TaskAct::New {
            team,
            project,
            draft,
            ..
        } = &entry.act
        {
            fold.write(draft);
            fold.team = Some(team.clone());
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
        self.steps.push(Step {
            at: at.0.millis,
            by: actor,
            part: if entry.murmur { TaskPart::Murmur } else { part },
            state: to,
            note: note(&entry.act),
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
            TaskAct::Review { by, .. } => !self.has_worked(&people.present(by, at)),
            TaskAct::Accept { .. } => {
                is_human
                    || (self.rounds < REVIEW_ROUNDS
                        && self
                            .reviewer
                            .as_ref()
                            .is_some_and(|one| !self.has_worked(one)))
            }
            TaskAct::GiveBack { .. } => {
                is_human
                    || self
                        .reviewer
                        .as_ref()
                        .is_some_and(|one| !self.has_worked(one))
            }
            TaskAct::Cancel { .. } | TaskAct::Edit { .. } => is_human || self.by_agent,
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
            self.reopen();
        }
        let is_human = !entry.murmur && !matches!(entry.by, Author::Agent(_));
        // Anything but a remark about it ends what it waited for.
        let is_remark = matches!(
            entry.act,
            TaskAct::Review { .. } | TaskAct::Allow { .. } | TaskAct::Carried { .. }
        );
        if !is_remark {
            self.waits = None;
        }
        match &entry.act {
            TaskAct::New {
                team,
                project,
                draft,
                ..
            } => {
                self.write(draft);
                self.team = Some(team.clone());
                self.project.clone_from(project);
                self.by_agent = matches!(entry.by, Author::Agent(_));
            }
            TaskAct::Edit { draft, .. } => self.write(draft),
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
                self.waits = Some(format!("a clearer text: {}", what.trim()));
            }
            TaskAct::Allow { .. } => self.allow(entry, true),
            TaskAct::Accept { .. }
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
        self.allowed.extend(entry.text.clone().filter(|_| is_human));
    }

    /// The Human allowed another text than it has now.
    pub(super) fn is_rewritten(&self) -> bool {
        !self.allowed.is_empty() && !self.allowed.contains(&self.seen)
    }

    /// A task that was closed begins anew. What was before may be deleted by now
    /// on some machines, so nothing may depend on it.
    fn reopen(&mut self) {
        *self = Self {
            state: self.state,
            last: self.last,
            title: std::mem::take(&mut self.title),
            text: std::mem::take(&mut self.text),
            seen: std::mem::take(&mut self.seen),
            team: self.team.take(),
            project: self.project.take(),
            counted: std::mem::take(&mut self.counted),
            ..Self::default()
        };
    }

    /// Somebody moved it in Plane.
    fn moved(&mut self, to: TaskState, at: u64) {
        if self.state.is_some_and(|state| !state.is_open()) && to.is_open() {
            self.reopen();
        }
        if matches!(to, TaskState::ToDo | TaskState::Later) {
            self.worker = None;
            self.given = None;
        }
        self.waits = None;
        self.state = Some(to);
        self.since = at;
        self.steps.push(Step {
            at,
            by: None,
            part: TaskPart::Human,
            state: to,
            note: "In Plane".into(),
        });
    }

    /// Takes over what Plane says. It counts for everything but the agents.
    pub(super) fn meet(&mut self, plane: &Task) {
        let state = plane.info.state;
        match self.state {
            Some(known) if known != state => self.moved(state, plane.info.since),
            Some(_) => {}
            None => {
                self.state = Some(state);
                self.since = plane.info.since;
            }
        }
        self.title.clone_from(&plane.info.title);
        self.text.clone_from(&plane.text);
        // A long text is cut here, but not for whoever asked Plane.
        self.seen = match plane.info.seen.as_str() {
            "" => text_mark(&self.title, &self.text),
            seen => seen.to_owned(),
        };
        self.team = Some(plane.info.team.clone());
    }
}

/// What a step says. What is only for the worker, or long, is left out.
fn note(act: &TaskAct) -> String {
    match act {
        TaskAct::Finish { result, .. } => result,
        TaskAct::GiveBack { missing, .. } => missing,
        TaskAct::Wait { what, .. } | TaskAct::Unclear { what, .. } => what,
        TaskAct::Stop { why, .. } | TaskAct::Move { why, .. } | TaskAct::Cancel { why, .. } => why,
        _ => "",
    }
    .trim()
    .to_owned()
}
