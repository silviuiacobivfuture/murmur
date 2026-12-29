//! What the machine checks on which somebody does something to a task: roles,
//! projects and texts. Others cannot check it again, since all of it changes.

use std::collections::BTreeSet;

use murmur_core::Address;
use murmur_proto::{
    AgentRef, Author, Finisher, MAX_TASK_NOTE, MAX_TASK_TEXT, MAX_TITLE, PlaneId, REVIEW_ROUNDS,
    Refused, TASKS_PER_HOUR, Task, TaskAct, TaskDraft, TaskEntry, TaskId, TaskPart, TaskState,
    TeamInfo, TeamRole, TeamSettings,
};

use super::{
    acts::{SESSIONS, Sessions, not_allowed},
    state::task_text,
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
        let TaskAct::New {
            team,
            project,
            draft,
            ..
        } = &mut entry.act
        else {
            return Err(EngineError::Internal);
        };
        if by_agent.is_some_and(|agent| self.present_lead() != Some(agent)) {
            let (state, who) = (TaskState::ToDo, &[TaskPart::Human, TaskPart::Lead]);
            return Err(Refused::TaskNotAllowed { state, who }.into());
        }
        let teams = self.task_teams();
        let known = teams.iter().find(|known| known.name == *team);
        let settings = known.and_then(|team| team.settings.as_ref());
        let projects = &settings.ok_or(Refused::TasksOff)?.projects;
        match (&project, projects.as_slice()) {
            (_, []) => return Err(Refused::TasksOff.into()),
            (None, [only]) => *project = Some(only.id.clone()),
            (None, several) => {
                let keys: Vec<_> = several.iter().map(|one| one.key.as_str()).collect();
                let which = format!("it does not say for which project, {}", keys.join(" or "));
                return Err(Refused::TaskForm(which).into());
            }
            (Some(id), all) if !all.iter().any(|one| one.id == *id) => {
                return Err(Refused::PlaneProject(id.0.clone()).into());
            }
            _ => {}
        }
        check_draft(draft)?;
        if !is_sure {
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

    /// The teams that have tasks and work in the project of this one.
    fn teams_for(&self, view: &View<'_>) -> Vec<TeamInfo> {
        let project = match &view.id {
            TaskId::Plane { project, .. } => Some(project),
            TaskId::New(_) => view.fold.project.as_ref(),
        };
        let mut teams = self.task_teams();
        teams.retain(|team| project.is_some_and(|project| works_in(team, project)));
        teams
    }

    pub(super) fn check_act(
        &self,
        view: &View<'_>,
        entry: &TaskEntry,
        all: &[View<'_>],
    ) -> Result<(), EngineError> {
        let teams = self.teams_for(view);
        if teams.is_empty() {
            return Err(Refused::TasksOff.into());
        }
        check_texts(&entry.act)?;
        let only_human = Refused::TaskNotAllowed {
            state: view.state,
            who: HUMAN,
        };
        let actor = match &entry.by {
            Author::Agent(agent) => Some(self.own_agent(agent)),
            Author::Human | Author::Somebody => None,
        };
        match &entry.act {
            TaskAct::Give { to, .. } => {
                // In the state it has, nobody could give it.
                if entry.act.allowed(view.state).is_none() {
                    return Err(not_allowed(view, &entry.act).into());
                }
                if actor.is_some() && self.is_foreign_task(view) {
                    return Err(only_human.into());
                }
                self.check_role(to, &teams, TeamRole::Worker)?;
            }
            TaskAct::Review { by, .. } => {
                if view.fold.has_worked(by) {
                    return Err(Refused::TaskOwnWork.into());
                }
                // Without a reviewer the lead looks at it.
                if self.present_lead().as_ref() != Some(by) {
                    self.check_role(by, &teams, TeamRole::Reviewer)?;
                }
            }
            TaskAct::Begin { .. } => {
                let busy = all.iter().find(|other| {
                    other.id != view.id
                        && other.state == TaskState::InWork
                        && other.fold.worker.is_some()
                        && other.fold.worker == actor
                });
                if let Some(busy) = busy {
                    return Err(Refused::TaskBusy(busy.key()).into());
                }
            }
            TaskAct::Accept { .. } | TaskAct::GiveBack { .. } => {
                let Some(actor) = &actor else { return Ok(()) };
                if view.fold.has_worked(actor) || self.has_begun(actor, view) {
                    return Err(Refused::TaskOwnWork.into());
                }
                let settings = settings_of(&teams, view);
                let is_humans = settings.is_some_and(|of| of.finisher == Finisher::Human)
                    || view.fold.rounds >= REVIEW_ROUNDS;
                if is_humans && matches!(entry.act, TaskAct::Accept { .. }) {
                    return Err(only_human.into());
                }
            }
            TaskAct::Cancel { .. } | TaskAct::Edit { .. }
                if actor.is_some() && !view.fold.by_agent =>
            {
                return Err(only_human.into());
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
        teams: &[TeamInfo],
        role: TeamRole,
    ) -> Result<(), EngineError> {
        let address = self
            .full_name(agent)
            .ok_or_else(|| Refused::TaskUnknown(agent.agent.to_string()))?;
        let wrong = |why: &str| {
            let agent = address.to_string();
            let why = why.to_owned();
            Err(Refused::TaskWrongAgent { agent, why }.into())
        };
        if !self.is_same_human(agent.machine) {
            return wrong("it belongs to another Human");
        }
        self.require_agent(&address)?;
        if has_role(&address, teams, role) {
            return Ok(());
        }
        let is_member = teams.iter().any(|team| team.members.contains(&address));
        match (is_member, role) {
            (false, _) => wrong("it is in no team that works in this project"),
            (true, TeamRole::Worker) => wrong("it does not have the role worker"),
            (true, TeamRole::Reviewer) => wrong("it does not have the role reviewer"),
        }
    }
}

/// Who has to do with a task, by the settings of its teams.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Seats {
    /// Its teams still have tasks turned on, and its project.
    pub is_on: bool,
    /// Its worker still has that role.
    pub worker: bool,
    /// Its reviewer still has that role, or leads.
    pub reviewer: bool,
    /// Who could review it, in no order. Without anybody else it is the lead.
    pub reviewers: Vec<Address>,
    pub lead: Option<Address>,
    pub finisher: Finisher,
}

impl Engine {
    pub fn seats(&self, task: &Task) -> Seats {
        let views = self.board.views();
        let view = views.iter().find(|view| Some(&view.id) == task.id.as_ref());
        let Some(view) = view else {
            return Seats::default();
        };
        let teams = self.teams_for(view);
        let is_ours = |agent: &Address| {
            let machine = self.members.find(&agent.machine);
            machine.is_some_and(|machine| self.is_same_human(machine))
        };
        let lead = self.lead();
        let has = |agent: &Option<Address>, role| {
            let is_it = |agent: &Address| {
                is_ours(agent) && self.require_agent(agent).is_ok() && has_role(agent, &teams, role)
            };
            agent.as_ref().is_some_and(is_it)
        };
        let members = teams.iter().flat_map(|team| &team.members);
        let mut reviewers: Vec<_> = members
            .filter(|agent| has(&Some((*agent).clone()), TeamRole::Reviewer))
            .cloned()
            .collect();
        reviewers.sort_by_key(ToString::to_string);
        reviewers.dedup();
        let settings = settings_of(&teams, view);
        Seats {
            is_on: !teams.is_empty(),
            worker: has(&task.info.worker, TeamRole::Worker),
            reviewer: has(&task.info.reviewer, TeamRole::Reviewer)
                || (task.info.reviewer.is_some() && task.info.reviewer == lead),
            reviewers,
            lead,
            finisher: settings.map_or(Finisher::Reviewer, |settings| settings.finisher),
        }
    }
}

/// Those of the team that the task is for.
fn settings_of<'a>(teams: &'a [TeamInfo], view: &View<'_>) -> Option<&'a TeamSettings> {
    let team = teams
        .iter()
        .find(|team| Some(&team.name) == view.fold.team.as_ref());
    team.or(teams.first())?.settings.as_ref()
}

fn works_in(team: &TeamInfo, project: &PlaneId) -> bool {
    let settings = team.settings.iter();
    let mut projects = settings.flat_map(|settings| &settings.projects);
    projects.any(|one| one.id == *project)
}

pub(super) fn has_role(agent: &Address, teams: &[TeamInfo], role: TeamRole) -> bool {
    teams.iter().any(|team| {
        // Settings can still have one that left.
        let settings = team.settings.iter();
        let mut members = settings.flat_map(|settings| &settings.members);
        team.members.contains(agent)
            && members.any(|one| one.agent == *agent && one.roles.contains(&role))
    })
}

fn words(title: &str) -> BTreeSet<String> {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|word| word.chars().count() >= MIN_WORD)
        .map(str::to_lowercase)
        .collect()
}

fn form(what: impl Into<String>) -> Result<(), Refused> {
    Err(Refused::TaskForm(what.into()))
}

/// Only what no list could show. The tools check how it is written.
fn check_draft(draft: &TaskDraft) -> Result<(), Refused> {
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
    if draft.done_when.trim().is_empty() {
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

fn check_texts(act: &TaskAct) -> Result<(), Refused> {
    let (texts, missing): (&[&String], _) = match act {
        TaskAct::Edit { draft, .. } => return check_draft(draft),
        TaskAct::Finish {
            result, checked, ..
        } => (&[result, checked], "it does not say what is possible now"),
        TaskAct::GiveBack { missing, .. } => (&[missing], "it does not say what is missing"),
        TaskAct::Stop { why, .. } | TaskAct::Move { why, .. } | TaskAct::Cancel { why, .. } => {
            (&[why], "it does not say why")
        }
        TaskAct::Unclear { what, .. } => (&[what], "it does not say what is not clear"),
        // Without a text it waits no longer.
        TaskAct::Wait { what, .. } => (&[what], ""),
        TaskAct::Give { note, .. } => (&[note], ""),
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
