//! What the machine checks on which somebody does something to a task: roles,
//! projects and texts. Others cannot check it again, since all of it changes.

use std::collections::BTreeSet;

use murmur_proto::{
    AgentRef, Author, Check, FlowRules, Held, Lack, MAX_TASK_NOTE, MAX_TASK_TEXT, MAX_TITLE,
    MOST_POINTS, PlaneId, ProjectRef, Refused, TASKS_PER_HOUR, TaskAct, TaskDraft, TaskEntry,
    TaskPart, TaskState, WorkRole, points,
};

use super::{
    acts::{SESSIONS, Sessions, not_allowed},
    pace::check_paced,
    text::task_text,
    view::View,
};
use crate::{Engine, EngineError};

const HOUR_MILLIS: u64 = 60 * 60 * 1000;
const HUMAN: &[TaskPart] = &[TaskPart::Human];
/// Shorter words are in every title.
const MIN_WORD: usize = 4;

impl Engine {
    pub(super) fn check_new(&mut self, entry: &mut TaskEntry, now: u64) -> Result<(), EngineError> {
        let is_sure = entry.sure;
        let by_agent = match &entry.by {
            Author::Agent(agent) => Some(self.own_agent(agent)),
            Author::Human | Author::Somebody => None,
        };
        let TaskAct::New { project, draft, .. } = &mut entry.act else {
            return Err(EngineError::Internal);
        };
        let is_free = by_agent.is_some() && self.is_free_project(project.as_ref());
        if by_agent.is_some() && !is_free {
            self.require_lead(&entry.by)?;
            self.require_ready()?;
        }
        self.settle_project(project)?;
        let rules = project.as_ref().map(|id| self.room_state().rules_for(id));
        let rules = rules.unwrap_or_default();
        check_draft(draft, rules.has(Check::Ready))?;
        if by_agent.is_some() && rules.has(Check::Ready) {
            check_size(draft)?;
        }
        if !is_sure && !rules.is_off() {
            self.check_alike(&draft.title)?;
        }
        let is_recent = |(at, entry): &&(crate::members::Moment, TaskEntry)| {
            matches!(entry.act, TaskAct::New { .. })
                && matches!(entry.by, Author::Agent(_))
                && at.0.millis.saturating_add(HOUR_MILLIS) > now
        };
        let recent = self.board.acts.values().filter(is_recent).count();
        if matches!(entry.by, Author::Agent(_)) && recent >= TASKS_PER_HOUR {
            return Err(Refused::TaskTooMany(TASKS_PER_HOUR).into());
        }
        entry.free = is_free;
        Ok(())
    }

    /// Fills in the project if the room has only one, and refuses one that no agent has.
    pub(super) fn settle_project(&self, project: &mut Option<PlaneId>) -> Result<(), Refused> {
        let projects = self.task_projects();
        match (&project, projects.as_slice()) {
            (_, []) => {
                let missing = self.no_tasks_because(true);
                return Err(missing.unwrap_or(Refused::TasksOff));
            }
            (None, [only]) => *project = Some(only.id.clone()),
            (None, several) => {
                let keys: Vec<_> = several.iter().map(|one| one.key.as_str()).collect();
                let which = format!("it does not say for which project, {}", keys.join(" or "));
                return Err(Refused::TaskForm(which));
            }
            (Some(id), all) if !all.iter().any(|one| one.id == *id) => {
                return Err(Refused::PlaneProject(id.0.clone()));
            }
            _ => {}
        }
        Ok(())
    }

    /// Refuses once what says nearly the same as an open task.
    fn check_alike(&self, title: &str) -> Result<(), Refused> {
        let new = words(title);
        let views = self.board.views();
        let alike = views.iter().filter(|view| {
            let old = words(&view.fold.title);
            let shared = new.intersection(&old).count();
            let all = new.union(&old).count();
            view.state.is_open() && shared > 0 && shared * 3 >= all * 2
        });
        let keys: Vec<_> = alike.map(View::key).collect();
        match keys.is_empty() {
            true => Ok(()),
            false => Err(Refused::TaskAlike(keys)),
        }
    }

    pub(super) fn present_lead(&self) -> Option<AgentRef> {
        let lead = self.last_lead()?;
        Some(AgentRef {
            machine: lead.machine,
            agent: lead.agent,
        })
    }

    /// The one agent of a room leads and works.
    pub fn is_alone(&self) -> bool {
        self.own_agents().len() <= 1
    }

    /// Work is handed out only in a room with a lead and somebody who works.
    fn require_ready(&self) -> Result<(), Refused> {
        match self.lacks().first() {
            Some(Lack::Lead) => Err(Refused::RoomNotReady("lead")),
            Some(Lack::Worker) if !self.is_alone() => Err(Refused::RoomNotReady("worker")),
            _ => Ok(()),
        }
    }

    /// The project of a task, if an agent here works in it and tasks are on.
    pub(super) fn project_for(&self, view: &View<'_>) -> Option<ProjectRef> {
        let project = view.project()?;
        let mut projects = self.task_projects().into_iter();
        projects.find(|one| one.id == *project)
    }

    pub(super) fn check_act(
        &self,
        view: &View<'_>,
        entry: &TaskEntry,
        all: &[View<'_>],
    ) -> Result<(), EngineError> {
        let project = self.project_for(view).ok_or(Refused::TasksOff)?;
        let rules = self.rules_of(view);
        // What murmur adds to the act of a free agent says nothing.
        if !(entry.free && entry.murmur) {
            check_texts(&entry.act, &rules)?;
        }
        let only_human = Refused::TaskNotAllowed {
            state: view.state,
            who: HUMAN,
        };
        let actor = match &entry.by {
            Author::Agent(agent) => Some(self.own_agent(agent)),
            Author::Human | Author::Somebody => None,
        };
        match &entry.act {
            TaskAct::Give { to, .. } if entry.free => self.require_own(to)?,
            TaskAct::Cancel { .. } | TaskAct::Edit { .. }
                if actor.is_some() && !view.fold.by_agent =>
            {
                return Err(only_human.into());
            }
            _ if entry.free => {}
            TaskAct::Edit { draft, .. } if actor.is_some() && rules.has(Check::Ready) => {
                check_size(draft)?;
            }
            TaskAct::Give { to, .. } => {
                // In the state it has, nobody could give it.
                if entry.act.allowed(view.state).is_none() {
                    return Err(not_allowed(view, &entry.act).into());
                }
                // One agent can have a goal as a whole, as long as it has no tasks.
                if view.fold.plan.is_goal && !self.parts(view, all).is_empty() {
                    return Err(Refused::Held(Held::Goal(view.key())).into());
                }
                if actor.is_some() && self.is_foreign_task(view) {
                    return Err(only_human.into());
                }
                if actor.is_some() {
                    self.require_ready()?;
                }
                if actor.is_some()
                    && self.present_lead() != actor
                    && let Some(worker) = view.fold.worker.as_ref().filter(|one| *one != to)
                {
                    let worker = self.address_of(worker).map(|one| one.to_string());
                    let worker = worker.unwrap_or_else(|| "another agent".into());
                    return Err(Refused::Held(Held::Taken(view.key(), worker)).into());
                }
                self.check_role(to, &project, WorkRole::Worker)?;
            }
            TaskAct::Review { by, .. } => {
                if self.has_worked_in(by, view, all) {
                    return Err(Refused::TaskOwnWork.into());
                }
                // Without a reviewer the lead looks at it.
                if self.present_lead().as_ref() != Some(by) {
                    self.check_role(by, &project, WorkRole::Reviewer)?;
                }
            }
            TaskAct::Allow { text, .. } => {
                if text.as_ref().is_some_and(|text| *text != view.fold.seen) && !entry.murmur {
                    return Err(rewritten("somebody wrote its text anew").into());
                }
            }
            TaskAct::Begin { .. }
            | TaskAct::Finish { .. }
            | TaskAct::Accept { .. }
            | TaskAct::Proof { .. }
                if actor.is_some() && self.is_foreign_task(view) =>
            {
                let what = "somebody else wrote its text anew after the Human allowed it. It \
                    waits until the Human allows it again";
                return Err(rewritten(what).into());
            }
            TaskAct::Finish { .. } if actor.is_some() && self.needs_care(view) => {
                let held = self.not_ready(view, all).unwrap_or(Held::Careful(None));
                return Err(Refused::Held(held).into());
            }
            TaskAct::Gate { check, set, .. } => self.check_gate(view, *check, *set)?,
            TaskAct::Plan { .. } | TaskAct::Risk { .. } => self.check_plan(view, entry, all)?,
            TaskAct::Written { .. } | TaskAct::Ran { .. } | TaskAct::Time { .. } => {
                check_paced(&entry.act)?;
            }
            TaskAct::Begin { .. } => {
                if let Some(held) = self.not_ready(view, all) {
                    return Err(Refused::Held(held).into());
                }
                let busy = all.iter().find(|other| {
                    other.id != view.id
                        && other.state == TaskState::InWork
                        && other.fold.worker.is_some()
                        && !other.fold.paced.is_written()
                        && other.fold.worker == actor
                });
                if let Some(busy) = busy {
                    return Err(Refused::TaskBusy(busy.key()).into());
                }
                let owed = actor
                    .as_ref()
                    .filter(|_| !self.is_quiet(view, all))
                    .and_then(|agent| self.owes_review(agent, all));
                if let Some(owed) = owed {
                    return Err(Refused::Held(Held::ReviewFirst(owed)).into());
                }
            }
            TaskAct::Accept { .. } | TaskAct::Proof { .. } | TaskAct::GiveBack { .. } => {
                let Some(actor) = &actor else { return Ok(()) };
                if self.has_worked_in(actor, view, all) || self.has_begun(actor, view) {
                    return Err(Refused::TaskOwnWork.into());
                }
                let is_accept = matches!(entry.act, TaskAct::Accept { .. });
                if is_accept && self.is_for_human(&rules, view) {
                    return Err(only_human.into());
                }
                // Before the state says so better, nothing has to be proven.
                if view.state == TaskState::Review && view.fold.reviewer.as_ref() == Some(actor) {
                    self.check_proof(view, entry).map_err(Refused::Held)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether the Claude behind an agent here began this task under any name.
    fn has_begun(&self, agent: &AgentRef, view: &View<'_>) -> bool {
        let session = self.agents.session_of(&agent.agent);
        let sessions: Sessions = self.load(SESSIONS).unwrap_or_default();
        let begun = session.and_then(|session| sessions.get(&session));
        begun.is_some_and(|ids| ids.iter().any(|id| view.fold.begun.contains(id)))
    }

    fn check_role(
        &self,
        agent: &AgentRef,
        project: &ProjectRef,
        role: WorkRole,
    ) -> Result<(), EngineError> {
        let address = self
            .address_of(agent)
            .ok_or_else(|| Refused::TaskUnknown(agent.agent.to_string()))?;
        let wrong = |why: String| {
            let agent = address.to_string();
            Err(Refused::TaskWrongAgent { agent, why }.into())
        };
        if !self.is_same_human(agent.machine) {
            return wrong("it belongs to another Human".into());
        }
        self.require_agent(&address)?;
        let leads = role == WorkRole::Worker && self.present_lead().as_ref() == Some(agent);
        if leads && !self.is_alone() {
            return Err(Refused::Held(Held::LeadFree).into());
        }
        match self.project_of(agent) {
            Some(own) if own.id == project.id => {}
            Some(own) => return wrong(format!("it works in {}, not in {}", own.key, project.key)),
            None => return wrong("it has no project".into()),
        }
        match leads || self.roles_of(agent).contains(&role) {
            true => Ok(()),
            false => wrong(format!("it does not have the role {}", role.word())),
        }
    }

    /// Whether an agent can have this part in tasks of a project.
    pub(super) fn has_role(&self, agent: &AgentRef, project: &ProjectRef, role: WorkRole) -> bool {
        self.check_role(agent, project, role).is_ok()
    }
}

fn words(title: &str) -> BTreeSet<String> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= MIN_WORD)
        .map(str::to_lowercase)
        .collect()
}

fn rewritten(what: &str) -> Refused {
    Refused::TaskChanged(what.into())
}

fn form(what: impl Into<String>) -> Result<(), Refused> {
    Err(Refused::TaskForm(what.into()))
}

/// Somebody has to check it in one go.
fn check_size(draft: &TaskDraft) -> Result<(), Refused> {
    match points(&draft.done_when).len() {
        count if count > MOST_POINTS => Err(Refused::Held(Held::TooBig(count))),
        _ => Ok(()),
    }
}

/// Only what no list could show. The tools check how it is written.
pub(super) fn check_draft(draft: &TaskDraft, is_checked: bool) -> Result<(), Refused> {
    let title = draft.title.trim();
    let count = title.chars().count();
    if title.is_empty() {
        return form("it has no title");
    }
    if title.chars().any(char::is_control) {
        return form("the title has more than one line");
    }
    if count > MAX_TITLE {
        return form(format!(
            "the title has {count} characters, not {MAX_TITLE} at most"
        ));
    }
    if is_checked && draft.done_when.trim().is_empty() {
        return form("it does not say how one can tell that it is done");
    }
    let size = task_text(draft).len();
    if size > MAX_TASK_TEXT {
        return form(format!(
            "the text has {size} bytes, not {MAX_TASK_TEXT} at most"
        ));
    }
    Ok(())
}

fn check_texts(act: &TaskAct, rules: &FlowRules) -> Result<(), Refused> {
    let (texts, missing): (&[&String], _) = match act {
        TaskAct::Edit { draft, .. } => return check_draft(draft, rules.has(Check::Ready)),
        TaskAct::Finish {
            result, checked, ..
        } => (&[result, checked], "it does not say what is possible now"),
        TaskAct::GiveBack { missing, .. } => (&[missing], "it does not say what is missing"),
        TaskAct::Stop { why, .. } | TaskAct::Move { why, .. } | TaskAct::Cancel { why, .. } => {
            (&[why], "it does not say why")
        }
        TaskAct::Unclear { what, .. } => (&[what], "it does not say what is not clear"),
        TaskAct::Comment { text, .. } => (&[text], "the comment is empty"),
        // Without a text it waits no longer.
        TaskAct::Wait { what, .. } => (&[what], ""),
        TaskAct::Give { note, .. } => (&[note], ""),
        TaskAct::Written { what, .. } => (&[what], "it does not say what is written"),
        _ => return Ok(()),
    };
    if !missing.is_empty() && texts.first().is_some_and(|text| text.trim().is_empty()) {
        return form(missing);
    }
    let longest = texts.iter().map(|text| text.chars().count()).max();
    match longest {
        Some(count) if count > MAX_TASK_NOTE => form(format!(
            "a text has {count} characters, not {MAX_TASK_NOTE} at most"
        )),
        _ => Ok(()),
    }
}
