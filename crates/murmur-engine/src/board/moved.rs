//! What Plane says about a task beside the log: somebody moved it there, or wrote it anew.

use murmur_proto::{AgentRef, Task, TaskPart, TaskState, TriedPoint};

use super::{
    state::{Fold, Step},
    story::Kind,
    text::{Did, text_mark},
};

impl Fold {
    /// A task that was closed begins anew. What was before may be deleted by now
    /// on some machines, so nothing may depend on it.
    pub(super) fn reopen(&mut self, from: TaskState, at: u64) {
        let is_back = from == TaskState::Done;
        *self = Self {
            reopened: is_back.then_some(at).or(self.reopened),
            began: Some(at),
            state: self.state,
            last: self.last,
            title: std::mem::take(&mut self.title),
            text: std::mem::take(&mut self.text),
            seen: std::mem::take(&mut self.seen),
            project: self.project.take(),
            counted: std::mem::take(&mut self.counted),
            plan: std::mem::take(&mut self.plan),
            paced: self.paced.again(),
            gates: std::mem::take(&mut self.gates),
            ..Self::default()
        };
    }

    /// Somebody moved it in Plane.
    pub(super) fn moved(&mut self, to: TaskState, at: u64) {
        if let Some(from) = self.state.filter(|from| !from.is_open() && to.is_open()) {
            self.reopen(from, at);
        }
        if matches!(to, TaskState::ToDo | TaskState::Later) {
            self.worker = None;
            self.given = None;
        }
        self.waits = None;
        self.paced.written = None;
        self.tried.clear();
        self.state = Some(to);
        self.since = at;
        self.steps.push(Step {
            at,
            by: None,
            part: TaskPart::Human,
            state: to,
            note: "In Plane".into(),
            did: Did::Moved,
            // Plane tells that itself.
            kind: Kind::Nothing,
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
        self.meet_text(plane);
    }

    /// All but the state.
    pub(super) fn meet_text(&mut self, plane: &Task) {
        self.plan.is_goal |= plane.info.place.goal;
        self.paced.meet(&plane.info.place);
        self.title.clone_from(&plane.info.title);
        self.text.clone_from(&plane.text);
        // A long text is cut here, but not for whoever asked Plane.
        self.seen = match plane.info.seen.as_str() {
            "" => text_mark(&self.title, &self.text),
            seen => seen.to_owned(),
        };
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
}
