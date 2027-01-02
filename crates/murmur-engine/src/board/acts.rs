//! Writes down what somebody does to a task.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    AgentRef, Author, EntryId, Event, Packed, Refused, TaskAct, TaskEntry, TaskId, TaskState,
};

use super::{Telling, state::Fate, state::Fold, subject, view::View};
use crate::{Engine, EngineError, members::Moment};

/// Which Claude began which tasks here. The log has only its name, and it can
/// leave and come back under another one.
pub(super) const SESSIONS: &str = "task_sessions";
pub(super) type Sessions = BTreeMap<String, Vec<EntryId>>;

/// Later than anything that was written.
fn last_moment(machine: MachineId) -> Moment {
    let end = Timestamp {
        millis: u64::MAX,
        counter: u32::MAX,
    };
    (end, machine, u64::MAX)
}

impl Engine {
    /// Does something to a task, for somebody on this machine. `saw` is the state
    /// that whoever does it looked at, and `sure` repeats what was refused once.
    pub fn act(
        &mut self,
        by: Author,
        act: TaskAct,
        saw: Option<TaskState>,
        sure: bool,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.act_telling(by, act, saw, sure, Vec::new(), now)
    }

    /// As `act`, and tells agents about it. Both happen or none.
    pub fn act_telling(
        &mut self,
        by: Author,
        act: TaskAct,
        saw: Option<TaskState>,
        sure: bool,
        tell: Vec<Telling>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let entry = TaskEntry {
            by,
            saw,
            sure,
            after: None,
            murmur: false,
            text: None,
            free: false,
            act,
        };
        let around = self.around(&entry.by, &entry.act);
        let by = entry.by.clone();
        self.transact(now, |engine| {
            for act in around.before {
                engine.act_alone(by.clone(), act, Vec::new(), now)?;
            }
            let id = engine.write_act(entry, tell, now)?;
            for act in around.after {
                let mut entry = alone(by.clone(), act);
                entry.murmur = !around.is_own;
                engine.write_act(entry, Vec::new(), now)?;
            }
            Ok(id)
        })
    }

    /// What murmur does by itself because of the rules for tasks. That it says so
    /// gives it no right that `by` does not have.
    pub fn act_alone(
        &mut self,
        by: Author,
        act: TaskAct,
        tell: Vec<Telling>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.write_act(alone(by, act), tell, now)
    }

    /// `act_telling`, right after what murmur saw of the same agent. Both or none.
    pub fn act_after(
        &mut self,
        by: Author,
        (first, act): (Option<TaskAct>, TaskAct),
        sure: bool,
        tell: Vec<Telling>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.transact(now, |engine| {
            if let Some(first) = first {
                engine.act_alone(by.clone(), first, Vec::new(), now)?;
            }
            engine.act_telling(by, act, None, sure, tell, now)
        })
    }

    /// The tasks whose text the Human allowed as it is now.
    pub fn allowed_as_written(&self) -> BTreeSet<TaskId> {
        let views = self.board.views().into_iter();
        let allowed = views.filter(|view| view.fold.allowed.contains(&view.fold.seen));
        allowed.map(|view| view.id).collect()
    }

    /// The Human wrote these tasks anew in Plane, before that is in the list. If
    /// they had allowed what was there, they need not do so again. If somebody else
    /// had changed it meanwhile, they may not have seen that, and are asked.
    pub fn rewritten_by_human(
        &mut self,
        tasks: &[(TaskId, String)],
        now: u64,
    ) -> Result<(), EngineError> {
        for (task, text) in tasks {
            let views = self.board.views();
            let view = views.iter().find(|view| view.id == *task);
            let is_kept = view.is_some_and(|view| {
                let fold = &view.fold;
                fold.allowed.contains(&fold.seen) && !fold.allowed.contains(text)
            });
            if !is_kept {
                continue;
            }
            let entry = TaskEntry {
                by: Author::Human,
                saw: None,
                sure: false,
                after: None,
                murmur: true,
                text: Some(text.clone()),
                free: false,
                act: TaskAct::Allow {
                    task: task.clone(),
                    text: None,
                },
            };
            match self.write_act(entry, Vec::new(), now) {
                // It went on in the meantime.
                Ok(_) | Err(EngineError::Refused(_)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn write_act(
        &mut self,
        mut entry: TaskEntry,
        tell: Vec<Telling>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        if let Author::Agent(name) = &entry.by {
            self.agents.named(name).ok_or(EngineError::NotEnabled)?;
        }
        if let TaskAct::Carried {
            entry: act,
            task,
            key,
            ..
        } = &mut entry.act
        {
            *key = self.board.known_key(*act, task.as_ref());
            return self.write_entry(None, &entry, now);
        }
        if let TaskAct::Propose {
            project,
            draft,
            about,
        } = &mut entry.act
        {
            self.check_proposal(&entry.by, project, draft, about.as_ref())?;
            return self.write_entry(None, &entry, now);
        }
        let own = self.id();
        let mut begun = None;
        let mut latest = self.board.people.last_choice().map(|at| at.0);
        if let TaskAct::Judge { .. } = &entry.act {
            self.check_judge(&entry)?;
            return self.write_entry(latest, &entry, now);
        }
        if let TaskAct::New { .. } = &entry.act {
            self.check_new(&mut entry, now)?;
        } else {
            let task = subject(last_id(own), &entry.act).ok_or(EngineError::Internal)?;
            let task = self.board.canonical(&task);
            let views = self.board.views();
            let view = views.iter().find(|view| view.id == task);
            let view = view.ok_or_else(|| Refused::TaskUnknown(self.typed(&task)))?;
            if entry.saw.is_some_and(|saw| saw != view.state) {
                let what = format!("it is in the state \"{}\" now", view.state.word());
                return Err(Refused::TaskChanged(what).into());
            }
            entry.saw = Some(view.state);
            entry.after = view.fold.last;
            if let TaskAct::PutAway { .. } = &entry.act {
                if let Author::Agent(_) = &entry.by {
                    return Err(not_allowed(view, &entry.act).into());
                }
                view.put_away(&mut entry)?;
                return self.write_entry(latest, &entry, now);
            }
            if view.is_unmade {
                let never = "Plane never took it, so it has to be created again".to_owned();
                return Err(Refused::TaskChanged(never).into());
            }
            entry.free = self.is_free_act(view, &entry);
            self.complete_proof(view, &mut entry.act);
            // What somebody did in Plane does not have to be said there.
            if !entry.murmur {
                self.complete_plan(&mut entry.act, &views);
            }
            self.check_act(view, &entry, &views)?;
            let is_yes = matches!(entry.act, TaskAct::Allow { .. } | TaskAct::Give { .. });
            if is_yes && !entry.murmur && !matches!(entry.by, Author::Agent(_)) {
                entry.text = Some(view.fold.seen.clone());
            }
            // The last word is the same fold that every machine makes of it.
            let mut tried: Fold = view.fold.clone();
            tried.take(last_moment(own), &entry, Fate::Unsent, &self.board.people);
            if tried.last == view.fold.last {
                return Err(not_allowed(view, &entry.act).into());
            }
            self.check_plane(view, &entry, now)?;
            let before = view.fold.last.and_then(|last| self.board.acts.get(&last));
            latest = latest.max(before.map(|(at, _)| at.0));
            if let (TaskAct::Begin { .. }, Author::Agent(name)) = (&entry.act, &entry.by) {
                begun = self.agents.session_of(name);
            }
        }
        self.transact(now, |engine| {
            let id = engine.write_entry(latest, &entry, now)?;
            if let Some(session) = begun {
                engine.note_session(session, id)?;
            }
            engine.tell(id, &entry.act, tell, now)?;
            Ok(id)
        })
    }

    fn write_entry(
        &mut self,
        latest: Option<Timestamp>,
        entry: &TaskEntry,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let packed = Packed::new(entry).map_err(|_| EngineError::Internal)?;
        self.record_over(latest, Event::Task(packed), now)
    }

    /// The same agent goes on in another Claude session, with what it began.
    pub(crate) fn carry_tasks(&mut self, from: &str, to: &str) -> Result<(), EngineError> {
        let mut sessions: Sessions = self.load(SESSIONS).unwrap_or_default();
        let Some(begun) = sessions.remove(from) else {
            return Ok(());
        };
        sessions.entry(to.to_owned()).or_default().extend(begun);
        let json = serde_json::to_vec(&sessions).map_err(|_| EngineError::Internal)?;
        self.pending.settings.push((SESSIONS, json));
        Ok(())
    }

    /// Remembers which Claude began a task, for as long as the log has it.
    fn note_session(&mut self, session: String, begun: EntryId) -> Result<(), EngineError> {
        let mut sessions: Sessions = self.load(SESSIONS).unwrap_or_default();
        sessions.entry(session).or_default().push(begun);
        sessions.retain(|_, ids| {
            ids.retain(|id| self.board.acts.contains_key(id));
            !ids.is_empty()
        });
        let json = serde_json::to_vec(&sessions).map_err(|_| EngineError::Internal)?;
        self.pending.settings.push((SESSIONS, json));
        Ok(())
    }

    /// An agent of this machine as entries name it.
    pub(super) fn own_agent(&self, agent: &Label) -> AgentRef {
        AgentRef {
            machine: self.id(),
            agent: agent.clone(),
        }
    }

    /// For an error, as people would type it.
    pub(super) fn typed(&self, task: &TaskId) -> String {
        match task {
            TaskId::New(entry) => crate::handover::short(*entry),
            TaskId::Plane { item, .. } => item.0.clone(),
        }
    }
}

/// What murmur writes by itself.
fn alone(by: Author, act: TaskAct) -> TaskEntry {
    TaskEntry {
        by,
        saw: None,
        sure: false,
        after: None,
        murmur: true,
        text: None,
        free: false,
        act,
    }
}

fn last_id(author: MachineId) -> EntryId {
    EntryId {
        author,
        sequence: u64::MAX,
    }
}

/// Who could do this in the present state.
pub(super) fn not_allowed(view: &View<'_>, act: &TaskAct) -> Refused {
    let allowed = act.allowed(view.state);
    Refused::TaskNotAllowed {
        state: view.state,
        who: allowed.map_or(&[], |(who, _)| who),
    }
}
