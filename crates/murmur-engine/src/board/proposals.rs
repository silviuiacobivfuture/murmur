//! What agents propose that do not lead. A proposal is no task and never goes to Plane. It
//! waits in the log until the lead or the Human answers, so the next lead finds it too.
//!
//! The first answer counts, and only from whoever led at that moment or from the Human.

use std::collections::BTreeMap;

use murmur_core::Address;
use murmur_proto::{
    AgentRef, Author, EntryId, Held, Judged, MAX_PROPOSALS, PlaneId, Proposal, ProposalAnswer,
    Refused, TaskAct, TaskDraft, TaskEntry, TaskId,
};

use super::{Board, Kept, id_at, text::task_text, view::KEEP_MILLIS};
use crate::{Engine, EngineError, handover::short, members::Moment};

#[derive(Debug, Default)]
pub(super) struct Proposals {
    asked: BTreeMap<EntryId, (Moment, TaskEntry)>,
    judged: BTreeMap<EntryId, BTreeMap<Moment, TaskEntry>>,
}

/// How the lead or the Human answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judging {
    pub proposal: EntryId,
    pub verdict: Judged,
    /// `None` with `Added` or `Changed`: just as it was proposed.
    pub task: Option<TaskId>,
    pub note: String,
}

fn wrong<T>(what: impl Into<String>) -> Result<T, EngineError> {
    Err(Refused::Held(Held::Proposal(what.into())).into())
}

impl Proposals {
    /// Keeps the two acts that are about no task. Gives back any other.
    pub(super) fn learn(&mut self, at: Moment, entry: TaskEntry) -> Option<TaskEntry> {
        match &entry.act {
            TaskAct::Propose { .. } => {
                self.asked.insert(id_at(at), (at, entry));
            }
            TaskAct::Judge {
                proposal: TaskId::New(id),
                ..
            } => {
                let judged = self.judged.entry(*id).or_default();
                judged.insert(at, entry);
            }
            TaskAct::Judge { .. } => {}
            _ => return Some(entry),
        }
        None
    }

    pub(super) fn forget(&mut self, id: EntryId) {
        self.asked.remove(&id);
        self.judged.retain(|_, all| {
            all.retain(|at, _| id_at(*at) != id);
            !all.is_empty()
        });
    }
}

impl Board {
    fn answered(&self, id: EntryId) -> Option<(Moment, &TaskEntry)> {
        let mut all = self.proposals.judged.get(&id)?.iter();
        let counts = |at: Moment, entry: &TaskEntry| match &entry.by {
            Author::Agent(agent) => {
                let by = AgentRef {
                    machine: at.1,
                    agent: agent.clone(),
                };
                self.people.lead_at(at) == Some(self.people.present(&by, at))
            }
            Author::Human | Author::Somebody => true,
        };
        all.find(|(at, entry)| counts(**at, entry))
            .map(|(at, entry)| (*at, entry))
    }

    fn proposer(&self, at: Moment, entry: &TaskEntry) -> Option<AgentRef> {
        let Author::Agent(agent) = &entry.by else {
            return None;
        };
        let by = AgentRef {
            machine: at.1,
            agent: agent.clone(),
        };
        Some(self.people.present(&by, at))
    }

    /// One that waits stays. One with an answer goes together with it.
    pub(super) fn keep_proposals(
        &self,
        kept: &mut Kept,
        now: u64,
        is_old: impl Fn(EntryId) -> bool,
    ) {
        for id in self.proposals.asked.keys() {
            let judged = self.proposals.judged.get(id).into_iter().flatten();
            let times: Vec<_> = judged.map(|(at, _)| *at).collect();
            let all: Vec<_> = times.iter().map(|at| id_at(*at)).chain([*id]).collect();
            let newest = times.last().map_or(0, |at| at.0.millis);
            let is_over = self.answered(*id).is_some()
                && newest.saturating_add(KEEP_MILLIS) <= now
                && all.iter().all(|one| is_old(*one));
            match is_over {
                true => kept
                    .together
                    .extend(all.iter().map(|one| (*one, all.clone()))),
                false => kept.needed.extend(all),
            }
        }
    }
}

impl Engine {
    /// The oldest first. Only those without an answer, unless `all`.
    pub fn proposals(&self, all: bool) -> Vec<(EntryId, Proposal)> {
        let projects = self.projects();
        let key = |task: &TaskId| {
            let views = self.board.views();
            let id = self.board.canonical(task);
            let view = views.iter().find(|view| view.id == id);
            view.map_or_else(|| self.typed(&id), |view| view.key())
        };
        let mut asked: Vec<_> = self.board.proposals.asked.iter().collect();
        asked.sort_by_key(|(_, (at, _))| *at);
        let shown = asked.into_iter().filter_map(|(id, (at, entry))| {
            let TaskAct::Propose {
                project,
                draft,
                about,
            } = &entry.act
            else {
                return None;
            };
            let answer = self.board.answered(*id);
            if answer.is_some() && !all {
                return None;
            }
            let by = self.board.proposer(*at, entry);
            let answer = answer.and_then(|(at, entry)| {
                let TaskAct::Judge {
                    verdict,
                    task,
                    note,
                    ..
                } = &entry.act
                else {
                    return None;
                };
                let by = self.board.proposer(at, entry);
                Some(ProposalAnswer {
                    verdict: *verdict,
                    task: task.as_ref().map(key),
                    note: note.clone(),
                    by: by.and_then(|by| self.address_of(&by)),
                    at: at.0.millis,
                })
            });
            let known = projects
                .iter()
                .find(|one| Some(&one.id) == project.as_ref());
            let proposal = Proposal {
                key: short(*id),
                by: by.and_then(|by| self.address_of(&by)),
                project: known.map(|one| one.key.clone()),
                about: about.as_ref().map(key),
                title: draft.title.trim().to_owned(),
                text: task_text(draft),
                at: at.0.millis,
                answer,
            };
            Some((*id, proposal))
        });
        shown.collect()
    }

    /// An agent here takes a task that nobody has, and begins it. Both or none.
    pub fn claim_task(
        &mut self,
        by: &Author,
        give: TaskAct,
        sure: bool,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let task = give.task().cloned().ok_or(EngineError::Internal)?;
        self.transact(now, |engine| {
            let id = engine.act(by.clone(), give, None, sure, now)?;
            engine.act_alone(by.clone(), TaskAct::Begin { task }, Vec::new(), now)?;
            Ok(id)
        })
    }

    /// What people type for one, also with an answer.
    pub fn proposal_id(&self, typed: &str) -> Result<EntryId, EngineError> {
        let typed = typed.trim();
        let mut all = self.board.proposals.asked.keys();
        match all.find(|id| short(**id).eq_ignore_ascii_case(typed)) {
            Some(id) => Ok(*id),
            None => wrong(format!("there is no proposal {typed}")),
        }
    }

    /// Whether an agent here leads, or nobody has to, since the Human does it.
    pub fn may_lead(&self, by: &Author) -> bool {
        match by {
            Author::Agent(agent) => self.present_lead() == Some(self.own_agent(agent)),
            Author::Human | Author::Somebody => true,
        }
    }

    /// Only the lead and the Human say what there is to do.
    pub(super) fn require_lead(&self, by: &Author) -> Result<(), Refused> {
        match self.may_lead(by) {
            true => Ok(()),
            false => Err(Refused::Held(Held::LeadOnly)),
        }
    }

    pub(super) fn check_proposal(
        &self,
        by: &Author,
        project: &mut Option<PlaneId>,
        draft: &TaskDraft,
        about: Option<&TaskId>,
    ) -> Result<(), EngineError> {
        let Author::Agent(agent) = by else {
            return wrong("the Human creates a task and does not propose it");
        };
        if let Some(about) = about {
            let views = self.board.views();
            let id = self.board.canonical(about);
            let view = views.iter().find(|view| view.id == id);
            let view = view.ok_or_else(|| Refused::TaskUnknown(self.typed(&id)))?;
            if !view.state.is_open() {
                return wrong("the task that it is about is over");
            }
            *project = view.project().cloned();
        }
        self.settle_project(project)?;
        super::checks::check_draft(draft, false)?;
        let own = self.own_agent(agent);
        let asked = self.board.proposals.asked.iter();
        let open = asked.filter(|(id, (at, entry))| {
            self.board.proposer(*at, entry).as_ref() == Some(&own)
                && self.board.answered(**id).is_none()
        });
        match open.count() {
            count if count >= MAX_PROPOSALS => Err(Refused::Held(Held::Proposals(count)).into()),
            _ => Ok(()),
        }
    }

    pub(super) fn check_judge(&self, entry: &TaskEntry) -> Result<(), EngineError> {
        let TaskAct::Judge {
            proposal,
            verdict,
            task,
            note,
        } = &entry.act
        else {
            return Err(EngineError::Internal);
        };
        self.require_lead(&entry.by)?;
        let TaskId::New(id) = proposal else {
            return wrong("there is no such proposal");
        };
        if !self.board.proposals.asked.contains_key(id) {
            return wrong(format!("there is no proposal {}", short(*id)));
        }
        if self.board.answered(*id).is_some() {
            return wrong(format!("{} has an answer already", short(*id)));
        }
        if *verdict == Judged::Refused && note.trim().is_empty() {
            return wrong("a refusal needs a reason");
        }
        if *verdict == Judged::Joined && task.is_none() {
            return wrong("it does not say with which task the proposal is joined");
        }
        if let Some(task) = task {
            let views = self.board.views();
            let id = self.board.canonical(task);
            if !views.iter().any(|view| view.id == id) {
                return Err(Refused::TaskUnknown(self.typed(&id)).into());
            }
        }
        Ok(())
    }

    /// Answers a proposal. If it is added or changed without a word about which task, the
    /// task is written just as it was proposed. All of it happens or none.
    pub fn judge(
        &mut self,
        by: &Author,
        how: Judging,
        sure: bool,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let Judging {
            proposal,
            verdict,
            mut task,
            note,
        } = how;
        let asked = self.board.proposals.asked.get(&proposal);
        let asked = asked.map(|(_, entry)| entry.act.clone());
        let act = |task| TaskAct::Judge {
            proposal: TaskId::New(proposal),
            verdict,
            task,
            note,
        };
        self.transact(now, |engine| {
            if let (
                None,
                Some(TaskAct::Propose {
                    project,
                    draft,
                    about,
                }),
            ) = (&task, asked)
            {
                // Checked first, or a task would be written for an answer that comes late.
                engine.require_lead(by)?;
                if engine.board.answered(proposal).is_some() {
                    return wrong(format!("{} has an answer already", short(proposal)));
                }
                match (verdict, about) {
                    (Judged::Added, _) => {
                        let new = TaskAct::New {
                            team: None,
                            project,
                            draft,
                            module: None,
                            later: false,
                        };
                        let id = engine.act(by.clone(), new, None, sure, now)?;
                        task = Some(TaskId::New(id));
                    }
                    (Judged::Changed, Some(about)) => {
                        let edit = TaskAct::Edit {
                            task: about.clone(),
                            draft,
                        };
                        engine.act(by.clone(), edit, None, sure, now)?;
                        task = Some(about);
                    }
                    (Judged::Changed, None) => {
                        return wrong("it does not say which task was changed for it");
                    }
                    _ => {}
                }
            }
            engine.act(by.clone(), act(task), None, sure, now)
        })
    }

    /// Answers to proposals of an agent here, the oldest first.
    pub fn proposals_answered(&self, me: &Address) -> Vec<(EntryId, Proposal)> {
        let mut all = self.proposals(true);
        all.retain(|(_, one)| one.answer.is_some() && one.by.as_ref() == Some(me));
        all
    }
}
