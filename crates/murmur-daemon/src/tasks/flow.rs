//! The way of work of each project, for `TaskAsk::Flow`. Any machine of the Human
//! can say it, since it follows from the log, Plane's list and who is there.

use std::collections::BTreeSet;

use murmur_core::Address;
use murmur_engine::{FlowRoom, Look, flow};
use murmur_proto::{FlowAgent, FlowRules, TaskFlows};

use super::around::Around;
use crate::{
    DaemonError,
    hub::{Hub, now},
    status,
};

/// `project` is a key, or `None` for all.
pub(crate) fn flows(hub: &Hub, project: Option<&str>) -> Result<TaskFlows, DaemonError> {
    // Not while the engine is held, see `Around::look`.
    let around = Around::look(hub)?;
    let is_away = |agent: &Address| {
        let seen = around.agent(agent, true);
        seen.is_none_or(|seen| seen.look == Look::Away)
    };
    hub.with(|active| {
        let engine = &active.engine;
        let tasks = super::all(hub, active);
        let settings = status::settings(hub, active);
        let came_back: BTreeSet<_> = engine.came_back(now());
        let wanted = settings.projects.into_iter().filter(|one| {
            let is_it = |typed: &str| typed.trim().eq_ignore_ascii_case(&one.key);
            settings.tasks && project.is_none_or(is_it)
        });
        let finisher = settings.finisher;
        let projects = wanted.map(|project| {
            let rules = FlowRules::new(&project.level, finisher, settings.lead_begins);
            let people = settings.agents.iter();
            let people = people.filter(|work| work.project.as_ref() == Some(&project.key));
            let people = people.map(|work| FlowAgent {
                agent: work.agent.clone(),
                roles: work.roles.clone(),
                doing: Vec::new(),
                reviewing: Vec::new(),
                away: is_away(&work.agent),
            });
            let room = FlowRoom {
                people: people.collect(),
                project,
                rules,
                came_back: came_back.clone(),
            };
            flow(room, &tasks, now())
        });
        let mut projects: Vec<_> = projects.collect();
        projects.sort_by(|a, b| a.project.cmp(&b.project));
        Ok::<_, DaemonError>(TaskFlows {
            projects,
            lead: engine.lead(),
            at: None,
            problem: None,
        })
    })
}
