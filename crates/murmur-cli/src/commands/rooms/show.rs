//! All about one room, and the parts of it that other views show too.

use murmur_core::{Address, Label};
use murmur_proto::{Author, MachineInfo, RoomSettings, Status, Work, WorkRole, Written};

use crate::{
    commands::{agents::policy_name, changes::finisher, defaults::Set, members},
    look::{Look, Tone, machine_state},
    text::{clean, clean_lines, count, indent},
};

pub fn words(roles: &[WorkRole]) -> Vec<&'static str> {
    roles.iter().map(|role| role.word()).collect()
}

/// Whether agents get tasks, and in which projects.
pub fn tasks(settings: &RoomSettings) -> String {
    let projects = settings.projects.iter();
    let keys: Vec<_> = projects.map(|one| clean(&one.key)).collect();
    match (settings.tasks, keys.is_empty()) {
        (false, _) => "off".into(),
        (true, true) => "on, but no agent has a project yet".into(),
        (true, false) => format!("on, in {}", keys.join(", ")),
    }
}

/// The agents that work in a project, by its key.
pub fn agents_in<'a>(status: &'a Status, key: &'a str) -> impl Iterator<Item = &'a Work> {
    let agents = status.settings.agents.iter();
    agents.filter(move |one| one.project.as_deref() == Some(key))
}

pub fn full(look: &Look, status: &Status, defaults: Set) -> String {
    let settings = &status.settings;
    let name = status.room.as_ref().map_or("none", Label::as_str);
    let mut text = look.paint(Tone::Strong, name) + "\n";
    text += &match members::lacks(status) {
        Some(lacks) => look.paint(Tone::Warn, indent(&lacks, 2, look.width).trim_end()) + "\n",
        None => look.paint(Tone::Good, "  Ready: it has a lead and a worker.") + "\n",
    };
    text += &agents(look, status);
    for (title, written) in [
        ("What it is for", &settings.purpose),
        ("When work is done", &settings.done),
        ("Rules", &settings.rules),
    ] {
        text += &part(look, title, written);
    }
    text += &works(look, settings);
    text += &people(look, status);
    text += &format!("\n{}", look.heading("Password and PIN"));
    let is_set = |is_set| if is_set { "set" } else { "not set" };
    for (name, value) in [
        ("PIN of this room", is_set(status.pin_set)),
        (
            "Default password for new rooms here",
            is_set(defaults.password),
        ),
        ("Default PIN for new rooms here", is_set(defaults.pin)),
    ] {
        text += &indent(&format!("{name}: {value}"), 2, look.width);
    }
    text + "\n"
        + &look.hint(
            "`murmur room --help` lists what you can change. `murmur room list` shows your other \
             rooms.",
        )
}

fn agents(look: &Look, status: &Status) -> String {
    let settings = &status.settings;
    let mut text = String::new();
    let mut group = |title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            text += &format!("\n{}", look.heading(title));
        }
        for line in lines {
            text += &indent(&line, 2, look.width);
        }
    };
    let lead = status.lead.as_ref();
    let leads = |one: &&Work| Some(&one.agent) == lead;
    let its_work = settings.agents.iter().find(leads);
    let line = |lead: &Address| match its_work {
        Some(work) => agent(settings, work, true),
        None => lead.to_string(),
    };
    group("Lead", lead.map(line).into_iter().collect());
    for project in &settings.projects {
        let title = format!("Project {}", clean(&project.key));
        let agents = agents_in(status, &project.key).filter(|one| !leads(one));
        let agents = agents.map(|one| agent(settings, one, false));
        group(&title, agents.collect());
    }
    let known = |key: &str| settings.projects.iter().any(|one| one.key == key);
    let others = settings.agents.iter().filter(|one| !leads(one));
    let others = others.filter(|one| !one.project.as_deref().is_some_and(known));
    let others = others.map(|one| agent(settings, one, false));
    group("Without a project", others.collect());
    let foreign = status.machines.iter().filter(|one| one.is_foreign);
    let foreign = foreign.flat_map(|machine| {
        let owner = owner(machine);
        let agents = machine.agents.iter();
        agents.map(move |one| format!("{}@{} of {owner}", one.name, machine.name))
    });
    group("Of other Humans", foreign.collect());
    text
}

fn agent(settings: &RoomSettings, one: &Work, leads: bool) -> String {
    let mut text = one.agent.to_string();
    let roles = words(&one.roles);
    if !roles.is_empty() {
        text += &format!(", {}", roles.join(" and "));
    } else if !leads {
        text += ", gets no tasks";
    }
    if let Some(project) = one.project.as_ref().filter(|_| leads) {
        text += &format!(", in {}", clean(project));
    }
    if settings.approval.is_some() && !one.counts {
        text += &format!(
            ". It came later, so the policy of the room does not count for it. `murmur policy \
             include {}` changes that",
            one.agent
        );
    }
    text
}

fn owner(machine: &MachineInfo) -> String {
    let name = machine.human.as_ref();
    name.map_or("another Human".into(), ToString::to_string)
}

fn works(look: &Look, settings: &RoomSettings) -> String {
    let approval = match settings.approval {
        Some(policy) => policy_name(policy),
        None => "not set, so the policy of each agent or machine counts",
    };
    let others = match settings.lead_begins {
        true => "the lead begins them",
        false => "you are asked before one begins",
    };
    let mut text = format!("\n{}", look.heading("How it works"));
    for (name, value) in [
        ("Messages between its agents", approval.into()),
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
            "- {}, {}: {}, {}, {review}",
            clean(&project.key),
            clean(&project.name),
            count(project.open, "open task", "open tasks"),
            super::level::word(&project.level)
        );
        text += &indent(&line, 4, look.width);
    }
    text
}

fn people(look: &Look, status: &Status) -> String {
    let mut text = format!("\n{}", look.heading("Machines"));
    for machine in &status.machines {
        let mut line = format!("{}, {}", machine.name, machine_state(machine).1);
        if machine.is_foreign {
            line += &format!(", of {}", owner(machine));
        }
        text += &indent(&line, 2, look.width);
    }
    text += &format!("\n{}", look.heading("Humans"));
    if status.humans.is_empty() {
        text += "  You alone\n";
    }
    for human in &status.humans {
        let name = human.name.as_ref().map(ToString::to_string);
        let mut line = match (name, human.is_you) {
            (Some(name), true) => format!("{name}, which is you"),
            (None, true) => "You".into(),
            (Some(name), false) => name,
            (None, false) => "Somebody without a name".into(),
        };
        if human.is_owner {
            line += ", owns the room";
        }
        text += &indent(&line, 2, look.width);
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
        part += look
            .paint(Tone::Quiet, &indent(&line, 2, look.width))
            .trim_end_matches('\n');
        part.push('\n');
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
