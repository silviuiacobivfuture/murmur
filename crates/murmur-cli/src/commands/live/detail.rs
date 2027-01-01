//! One thing of the list with everything that is known about it.

use murmur_core::Address;
use murmur_proto::{
    Ask, Choice, Event, Item, MachineInfo, Permission, Sender, Status, Update, group_of,
};

use super::{Model, told};
use crate::{
    commands::{
        agents, changes,
        messages::{self, Names, block},
        overview::{Line, Target, Waits},
        requests,
        rooms::agents_in,
        tasks,
    },
    daemon::this_machine,
    ids::short,
    look::{Look, Tone, agent_state, machine_state},
    text::{clean, clean_lines, count, indent, reflow},
};

pub fn name(at: &Target, model: &Model) -> String {
    match at {
        Target::Waits(_) | Target::Task(_) => model.waits(at).map_or(String::new(), Waits::title),
        Target::Machine(name) => format!("machine {name}"),
        Target::Agent(agent) => format!("agent {agent}"),
        Target::Project(key) => format!("project {}", clean(key)),
    }
}

pub fn view(look: &Look, model: &Model, at: &Target) -> Vec<String> {
    let status = &model.status;
    let text = match at {
        Target::Waits(_) | Target::Task(_) => model
            .waits(at)
            .map_or(String::new(), |waits| waiting(look, status, waits)),
        Target::Machine(name) => {
            let mut machines = status.machines.iter();
            let machine = machines.find(|machine| machine.name == *name);
            machine.map_or(String::new(), |it| machine_view(look, status, it))
        }
        Target::Agent(agent) => agent_view(look, model, agent),
        Target::Project(key) => {
            let group = group_of(key);
            let mut text = format!("What you send to @{group} goes to each of these agents.\n\n");
            for one in agents_in(status, key) {
                text += &format!("{}\n", member_line(look, status, &one.agent));
            }
            text
        }
    };
    let text = reflow(&format!("\n{}", text.trim_end()), look.width);
    text.lines().map(str::to_owned).collect()
}

/// The whole of what waits, since the answer depends on it.
pub fn waiting(look: &Look, status: &Status, waits: Waits) -> String {
    match waits {
        Waits::Approval(item) | Waits::Question(item) => {
            let names = Names::new(status, std::slice::from_ref(item));
            block(look, &names, item, true)
        }
        Waits::Dialog(item) => dialog(look, item),
        Waits::Role(request) => format!(
            "{}\n{}\n\n{}\n",
            requests::card(look, request, None),
            requests::what_next(request, this_machine(status)),
            requests::CARE
        ),
        Waits::Change(change, status) => format!(
            "{}\n{}\n",
            changes::card(look, change, Some(status), &short(change.id)),
            changes::CARE
        ),
        Waits::Task(task, wish) => tasks::card(look, task, wish),
    }
}

fn dialog(look: &Look, item: &Item) -> String {
    let Event::Dialog(dialog) = &item.event else {
        return String::new();
    };
    let questions = match &dialog.ask {
        Ask::Permission(asked) => return permission(look, asked),
        Ask::Questions(questions) => questions,
    };
    choices(look, questions)
        + "You can also write an answer of your own. The terminal of that Claude asks the same, \
           and the first answer counts.\n"
}

/// The questions of Claude, with the numbers that `murmur questions answer` takes.
pub fn choices(look: &Look, questions: &[Choice]) -> String {
    let mut text = String::new();
    for question in questions {
        let lines = indent(&clean_lines(&question.text), 0, look.width);
        text += &format!("{}\n", look.paint(Tone::Strong, lines.trim_end()));
        if question.several {
            text += &format!("{}\n", look.paint(Tone::Quiet, "Choose one or more."));
        }
        for (offer, number) in question.options.iter().zip(1..) {
            let label = look.paint(Tone::Title, &clean(&offer.label));
            text += &format!("  {number}. {label}\n");
            if !offer.description.is_empty() {
                text += &indent(&clean_lines(&offer.description), 5, look.width);
            }
        }
        text.push('\n');
    }
    text
}

fn permission(look: &Look, asked: &Permission) -> String {
    let shown = clean_lines(&asked.detail);
    let mut text = format!(
        "It wants to use {} once. {}\n\n",
        look.paint(Tone::Strong, &clean(&asked.tool)),
        if asked.is_cut {
            "This is only a part of it:"
        } else {
            "This is all of it:"
        }
    );
    text += &indent(&shown, 2, look.width);
    for warning in warnings(asked) {
        text += &format!("\n{}\n", look.paint(Tone::Bad, &format!("! {warning}")));
    }
    text
}

/// Why it may be better to deny it.
pub fn warnings(asked: &Permission) -> Vec<&'static str> {
    let mut warnings = Vec::new();
    let given = asked.detail.replace("\r\n", "\n").replace('\t', "    ");
    if clean_lines(&asked.detail) != given.trim_end_matches('\n') {
        warnings.push(
            "It has invisible characters, which are left out here. That can be a trick. If you \
             do not know why, deny it.",
        );
    }
    if asked.is_cut {
        warnings.push(
            "You do not see everything, because it is too long. To be safe, deny it and ask the \
             agent for smaller steps.",
        );
    }
    warnings
}

/// Rows of a word and what it stands for.
fn facts(look: &Look, rows: &[(&str, String)]) -> String {
    let rows = rows.iter().filter(|(_, what)| !what.trim().is_empty());
    rows.map(|(name, what)| {
        let body = indent(what, 14, look.width);
        let name = look.paint(Tone::Quiet, &format!("{name:<12}"));
        format!("{name}  {}\n", body.trim())
    })
    .collect()
}

fn machine_view(look: &Look, status: &Status, machine: &MachineInfo) -> String {
    let (sign, word, tone) = machine_state(machine);
    let known = machine.facts.as_ref();
    let is_main = status.roles.main.as_ref();
    let is_main = is_main.is_some_and(|main| main.machine == machine.name);
    let update = match known.and_then(|facts| facts.update.as_ref()) {
        Some(Update::Running) => "running".into(),
        Some(Update::Failed(failure)) => format!("failed. {}", told(failure)),
        Some(Update::Current) => "it has the newest version".into(),
        None => String::new(),
    };
    let delay = machine.round_trip_micros.filter(|_| machine.online);
    let mut text = facts(
        look,
        &[
            ("State", look.paint(tone, &format!("{sign} {word}"))),
            (
                "Belongs to",
                match (&machine.human, machine.is_foreign) {
                    (_, false) => "you".into(),
                    (Some(human), true) => human.to_string(),
                    (None, true) => "another Human".into(),
                },
            ),
            (
                "Role",
                if is_main {
                    "main machine, which serves the page".into()
                } else {
                    String::new()
                },
            ),
            (
                "Version",
                known.map_or(String::new(), |facts| clean(&facts.version)),
            ),
            ("Update", update),
            (
                "Delay",
                delay.map_or(String::new(), |micros| {
                    format!("{} ms", micros.div_ceil(1000))
                }),
            ),
            (
                "Queued",
                match machine.queued {
                    0 => String::new(),
                    queued => format!(
                        "{} for it, until it is back",
                        count(queued as usize, "message waits", "messages wait")
                    ),
                },
            ),
        ],
    );
    text += &format!("\n{}", look.heading("Its agents"));
    if machine.agents.is_empty() {
        text += "None. Type /murmur in a Claude Code session there to add one.\n";
    }
    for agent in &machine.agents {
        let at = Address {
            agent: agent.name.clone(),
            machine: machine.name.clone(),
        };
        text += &format!("{}\n", member_line(look, status, &at));
    }
    if !machine.online && !machine.is_this {
        text += &format!(
            "\nSwitch {} on. If it is on, run `murmur fix` in a terminal there.\n",
            machine.name
        );
    }
    text
}

fn member_line(look: &Look, status: &Status, at: &Address) -> String {
    let line = Line::new(look, look.width.unwrap_or(80));
    let found = status.machines.iter().find(|it| it.name == at.machine);
    let found = found.and_then(|machine| {
        let agent = machine.agents.iter().find(|it| it.name == at.agent)?;
        Some((machine, agent))
    });
    let line = line.put(Tone::Agent, &at.to_string());
    let Some((machine, agent)) = found else {
        return line.put(Tone::Quiet, "  not there now").end();
    };
    let (sign, word, tone) = agent_state(machine, agent);
    line.put(tone, &format!("  {sign} {word}"))
        .put(Tone::Quiet, &format!("  {}", agents::doing(machine, agent)))
        .end()
}

fn agent_view(look: &Look, model: &Model, at: &Address) -> String {
    let status = &model.status;
    let machine = status.machines.iter().find(|it| it.name == at.machine);
    let found = machine.and_then(|machine| {
        let agent = machine.agents.iter().find(|it| it.name == at.agent)?;
        Some((machine, agent))
    });
    let Some((machine, agent)) = found else {
        return String::new();
    };
    let (sign, word, tone) = agent_state(machine, agent);
    let since = look.since(agent.since);
    let state = look.paint(tone, &format!("{sign} {word}"));
    let mut settings = status.settings.agents.iter();
    let work = settings.find(|one| one.agent == *at);
    let roles = work.map_or(&[][..], |work| &work.roles).iter();
    let mut roles: Vec<_> = roles.map(|role| role.word()).collect();
    if agents::is_lead(status, machine, agent) {
        roles.insert(0, "the lead of this room");
    }
    let project = work.and_then(|work| work.project.as_deref());
    let mut text = facts(
        look,
        &[
            (
                "State",
                if since.is_empty() {
                    state
                } else {
                    format!("{state} for {since}")
                },
            ),
            ("Role", roles.join(", ")),
            ("Called", agents::title(agent)),
            ("Works on", agents::doing(machine, agent)),
            ("Folder", agents::folder(machine, &agent.folder)),
            (
                "Messages",
                format!(
                    "policy {}",
                    agents::policy_text(&agents::reach(status, machine, agent))
                ),
            ),
            ("Project", project.map_or(String::new(), clean)),
        ],
    );
    let names = Names::new(status, &model.items);
    let concerns = |item: &&Item| match &item.event {
        Event::Message(message) => {
            let is_sender = matches!(&message.from, Sender::Agent(name)
                if *name == at.agent && item.machine == at.machine);
            is_sender || message.to == *at
        }
        Event::Answer(answer) => answer.from == at.agent && item.machine == at.machine,
        _ => false,
    };
    let last: Vec<_> = model.items.iter().filter(concerns).take(5).collect();
    if !last.is_empty() {
        text += &format!("\n{}", look.heading("Its newest messages"));
        for item in last {
            text += &messages::block(look, &names, item, false);
        }
    }
    text + &format!("\nWrite to it with `murmur send {at} \"...\"`.\n")
}
