//! What a team has: for one in full, and in a line for lists.

use murmur_core::{Address, Label};
use murmur_proto::{Author, Status, TeamInfo, TeamRole, TeamSettings, Written};

use super::owner;
use crate::{
    commands::{agents::policy_name, changes::finisher},
    look::{Look, Tone},
    text::{clean, clean_lines, count, indent},
};

pub fn words(roles: &[TeamRole]) -> Vec<&'static str> {
    let word = |role: &TeamRole| match role {
        TeamRole::Worker => "worker",
        TeamRole::Reviewer => "reviewer",
    };
    roles.iter().map(word).collect()
}

/// A member, whose it is, and its roles if it has any.
pub fn member(status: &Status, team: &TeamInfo, agent: &Address) -> String {
    let mut text = agent.to_string();
    if let Some(owner) = owner(status, agent) {
        text += &format!(" of {owner}");
    }
    let settings = team.settings.as_ref();
    let mut members = settings.into_iter().flat_map(|all| &all.members);
    let roles = members.find(|one| one.agent == *agent);
    let roles = roles.map_or(Vec::new(), |one| words(&one.roles));
    if !roles.is_empty() {
        text += &format!(" ({})", roles.join(", "));
    }
    text
}

/// The keys of its projects, or that tasks are off.
pub fn tasks(settings: &TeamSettings) -> String {
    let keys: Vec<_> = settings
        .projects
        .iter()
        .map(|one| clean(&one.key))
        .collect();
    match (settings.tasks, keys.is_empty()) {
        (false, _) => "off".into(),
        (true, true) => "on, but it has no project yet".into(),
        (true, false) => format!("on, in {}", keys.join(", ")),
    }
}

pub fn full(look: &Look, status: &Status, team: &TeamInfo) -> String {
    let name = look.paint(Tone::Strong, &format!("@{}", team.name));
    let size = count(team.members.len(), "agent", "agents");
    let mut text = format!("{name}  {}\n", look.paint(Tone::Quiet, &size));
    let Some(settings) = &team.settings else {
        let members: Vec<_> = team
            .members
            .iter()
            .map(|one| member(status, team, one))
            .collect();
        return text + &indent(&members.join(", "), 2, look.width);
    };
    for (title, written) in [
        ("What it is for", &settings.purpose),
        ("When work is done", &settings.done),
        ("Rules", &settings.rules),
    ] {
        text += &part(look, title, written);
    }
    text += &format!("\n{}", look.heading("Members"));
    for one in &settings.members {
        let mut line = format!("- {}", member(status, team, &one.agent));
        if let Some(policy) = one.approval {
            line += &format!(", messages in this team: {}", policy_name(policy));
        }
        if !one.counts && (one.approval.is_some() || settings.approval.is_some()) {
            line += ". The approvals of the team do not count for it before you say yes";
        }
        text += &indent(&line, 2, look.width);
    }
    if settings.members.is_empty() {
        text += "  Nobody yet\n";
    }
    text += &format!("\n{}", look.heading("How it works"));
    let approval = match settings.approval {
        Some(policy) => policy_name(policy),
        None => "not set, so the setting of each agent counts",
    };
    let others = match settings.lead_begins {
        true => "the lead begins them",
        false => "you are asked before one begins",
    };
    for (name, value) in [
        ("Messages among each other", approval.into()),
        ("Tasks", tasks(settings)),
        ("Language of tasks", settings.language.name().into()),
        ("Who finishes tasks", finisher(settings.finisher).into()),
        ("Tasks that others write", others.into()),
    ] {
        text += &indent(&format!("{name}: {value}"), 2, look.width);
    }
    for project in &settings.projects {
        let review = match &project.review {
            Some(state) => format!("“{}” means Review", clean(state)),
            None => "a label marks Review".into(),
        };
        let line = format!(
            "- {}, {}: {}, {review}",
            clean(&project.key),
            clean(&project.name),
            count(project.open, "open task", "open tasks")
        );
        text += &indent(&line, 4, look.width);
    }
    text
}

fn part(look: &Look, title: &str, written: &Written) -> String {
    let mut part = format!("\n{}", look.heading(title));
    match written.text.trim() {
        "" => part += &indent("Nothing yet", 2, look.width),
        text => part += &indent(&clean_lines(text), 2, look.width),
    }
    if let Some(by) = &written.by {
        let line = format!(
            "{}, {}",
            author(by, written.machine.as_ref()),
            look.time(written.at)
        );
        part += &look.paint(Tone::Quiet, &indent(&line, 2, look.width));
        if !part.ends_with('\n') {
            part.push('\n');
        }
    }
    part
}

fn author(by: &Author, machine: Option<&Label>) -> String {
    let machine = machine.map_or("another machine", Label::as_str);
    match by {
        Author::Human => "Written by you".into(),
        Author::Somebody => format!("Changed on {machine}"),
        Author::Agent(agent) => format!("Written by {agent}@{machine}"),
    }
}
