//! The machines with their agents as a tree, and the projects.

use murmur_core::Address;
use murmur_proto::{AgentInfo, ContextUse, Fill, MachineInfo, Status, Update};

use super::{Rows, Target};
use crate::{
    commands::{agents, rooms::agents_in, usage},
    look::{Tone, agent_state, machine_state},
    text::{clean, count, width},
};

/// Where the columns of machines and their agents begin.
struct Places {
    state: usize,
    since: usize,
    doing: usize,
}

const LEAD: &str = "  lead";

pub fn show(rows: &mut Rows, status: &Status) {
    let is_online = |machine: &&MachineInfo| machine.online || machine.is_this;
    let online = status.machines.iter().filter(is_online).count();
    let more = format!("{online} of {} online", status.machines.len());
    rows.heading(Tone::Title, "Machines and their agents", &more);
    let mut names = Vec::new();
    for machine in &status.machines {
        names.push(2 + width(machine.name.as_str()));
        names.extend(machine.agents.iter().map(|agent| {
            let role = match agents::is_lead(status, machine, agent) {
                true => width(LEAD),
                false => 0,
            };
            5 + width(agent.name.as_str()) + role
        }));
    }
    // One long name must not leave the others without room.
    let state = names
        .into_iter()
        .max()
        .unwrap_or(0)
        .min((rows.width / 3).max(28))
        + 2;
    let places = Places {
        state,
        since: state + 15,
        doing: state + 21,
    };
    for machine in &status.machines {
        machine_row(rows, status, machine, &places);
        for (index, agent) in machine.agents.iter().enumerate() {
            let is_last = index + 1 == machine.agents.len();
            agent_row(rows, status, (machine, agent), is_last, &places);
        }
    }
    for one in agents::silent(status) {
        let text = format!("! {}: {}. {}", one.agent, one.what, one.next);
        rows.text(Tone::Warn, 2, &clean(&text));
    }
    if status.machines.iter().all(|it| it.agents.is_empty()) {
        rows.text(Tone::Quiet, 2, &agents::no_agents(status));
    }
    if status.machines.len() < 2 && status.problems.is_empty() {
        let hint = "To add another machine, install murmur there and run `murmur setup`.";
        rows.text(Tone::Quiet, 2, hint);
    }
}

fn machine_row(rows: &mut Rows, status: &Status, machine: &MachineInfo, places: &Places) {
    let (sign, word, tone) = machine_state(machine);
    let mut line = rows
        .line()
        .put(tone, sign)
        .put(Tone::Strong, &format!(" {}", machine.name))
        .to(places.state)
        .put(tone, word);
    let page = status.page_holder();
    if page.is_some_and(|page| page.id == machine.id) {
        line = line.put(Tone::Title, "  serves the page");
    }
    if machine.is_foreign {
        let owner = machine.human.as_ref();
        let owner = owner.map_or("somebody else".into(), ToString::to_string);
        line = line.put(Tone::Guest, &format!("  of {owner}"));
    }
    line = match &machine.facts {
        Some(facts) => {
            let version = clean(&facts.version);
            let line = line.put(Tone::Quiet, &format!("  murmur {version}"));
            match &facts.update {
                Some(Update::Running) => line.put(Tone::Warn, ", updating"),
                Some(Update::Failed(_)) => line.put(Tone::Bad, ", update failed"),
                Some(Update::Current) | None => line,
            }
        }
        None if machine.online => line.put(Tone::Warn, "  murmur 0.1.1 or older"),
        None => line,
    };
    if machine.queued > 0 {
        let waiting = format!("  {} queued for it", machine.queued);
        line = line.put(Tone::Warn, &waiting);
    }
    rows.push(line, Some(Target::Machine(machine.name.clone())));
}

fn agent_row(
    rows: &mut Rows,
    status: &Status,
    (machine, agent): (&MachineInfo, &AgentInfo),
    is_last: bool,
    places: &Places,
) {
    let (sign, word, tone) = agent_state(machine, agent);
    let is_leading = agents::is_lead(status, machine, agent);
    let branch = if is_last { "  └─ " } else { "  ├─ " };
    let mut line = rows.line().put(Tone::Quiet, branch);
    line = match (is_leading, machine.is_foreign) {
        (true, _) => line
            .put(Tone::Lead, agent.name.as_str())
            .put(Tone::Lead, LEAD),
        (_, true) => line.put(Tone::Guest, agent.name.as_str()),
        _ => line.put(Tone::Agent, agent.name.as_str()),
    };
    line = line
        .to(places.state)
        .put(tone, &format!("{sign} {word}"))
        .to(places.since)
        .put(Tone::Quiet, &rows.look.since(agent.since))
        .to(places.doing);
    let doing = agents::doing(machine, agent);
    let doing = match doing.trim() {
        "" => clean(&agent.title),
        doing => doing.to_owned(),
    };
    let at = Address {
        agent: agent.name.clone(),
        machine: machine.name.clone(),
    };
    // There is a word for it only once it is nearly full.
    let percent = status.context_of(&at).and_then(ContextUse::percent);
    if let Some(percent) = percent.filter(|percent| Fill::of(*percent) != Fill::Free) {
        let words = format!("context {}  ", usage::short(percent));
        line = line.put(usage::tone(percent), &words);
    }
    rows.push(line.put(Tone::Plain, &doing), Some(Target::Agent(at)));
}

/// Which agents work in which project.
pub fn projects(rows: &mut Rows, status: &Status) {
    let projects = &status.settings.projects;
    if projects.is_empty() {
        return;
    }
    let more = count(projects.len(), "project", "projects");
    rows.heading(Tone::Title, "Projects", &more);
    let widest = projects.iter().map(|one| width(&clean(&one.key)));
    let at = widest.max().unwrap_or(0).min(rows.width / 2) + 4;
    for project in projects {
        let agents = agents_in(status, &project.key);
        let agents: Vec<_> = agents.map(|one| one.agent.to_string()).collect();
        let open = count(project.open, "open task", "open tasks");
        let line = rows
            .line()
            .put(Tone::Strong, &format!("  {}", clean(&project.key)))
            .to(at)
            .put(Tone::Quiet, &format!("{open}  "))
            .put(Tone::Plain, &agents.join(", "));
        rows.push(line, Some(Target::Project(project.key.clone())));
    }
}
