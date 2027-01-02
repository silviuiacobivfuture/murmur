//! Versions, updates and restarts of any machine and agent.

use eframe::egui::{Label, RichText, Role, Ui, WidgetInfo};
use murmur_core::{Address, Label as Name};
use murmur_proto::{AgentInfo, MachineInfo, Request, Status, Update};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    look,
    overlays::confirm::Confirm,
    text,
    theme::{self, Tone},
    views::joining,
};

/// Only the crown on a small window, where the name needs the room.
pub fn lead_badge(ui: &mut Ui) {
    let name = "Lead";
    let word = if theme::is_small(ui) { "" } else { name };
    let badge = kit::lead_badge(ui, word);
    badge.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    let tip = match word {
        "" => format!("{name}. {}", look::LEAD),
        _ => look::LEAD.to_owned(),
    };
    badge.on_hover_text(tip);
}

pub fn update_button(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    let busy = updating(machine).then_some("It is updating now");
    let old = too_old(machine)
        .then_some("Run `murmur update` on that machine once. Later versions update from here");
    let update = Button::new("Update")
        .icon(icons::DOWNLOAD_SIMPLE)
        .blocked(app.model.blocked().or(old).or(busy));
    if ui.add(update).clicked() {
        ask(app, vec![machine.name.clone()]);
    }
}

/// Why the button for its update is off, with the way that works once.
pub fn too_old_part(app: &mut App, ui: &mut Ui, machine: &MachineInfo) {
    if !too_old(machine) {
        return;
    }
    let words = format!(
        "This murmur cannot be updated from here. Run this command on {} once. Later versions \
         update from here.",
        machine.name
    );
    kit::note(ui, words);
    let command = "murmur update";
    if joining::command_line(ui, command) {
        ui.ctx().copy_text(command.to_owned());
        app.notices.done("Copied".into(), None);
    }
}

/// The version of a machine, and how its update went.
pub fn version(ui: &mut Ui, machine: &MachineInfo) {
    let Some((text, tone)) = describe(machine) else {
        return;
    };
    let shown = kit::text(ui, text, theme::regular(theme::SMALL), Some(tone));
    if let Some(Update::Failed(failure)) = update_of(machine) {
        let about = format!("{}\n{}\n{}", failure.message, failure.why, failure.fix);
        shown.on_hover_text(text::clean(&about));
    }
}

/// One button for the whole room.
pub fn update_all(app: &mut App, ui: &mut Ui, status: &Status) {
    const ABOUT: &str = "Installs the newest signed release. Agents keep running.";
    let narrow = ui.available_width() < super::machines::NARROW;
    kit::controls(ui, |ui| {
        let mut own = status.machines.iter().filter(|m| !m.is_foreign);
        let blocked = own.all(updating);
        let blocked = blocked.then_some("All machines are updating now");
        let is_shared = status.machines.iter().any(|m| m.is_foreign);
        let label = if is_shared {
            "Update all of your machines"
        } else {
            "Update every machine"
        };
        let update = Button::new(label)
            .icon(icons::DOWNLOAD_SIMPLE)
            .blocked(app.model.blocked().or(blocked));
        if ui.add(update).clicked() {
            ask(app, Vec::new());
        }
        if !narrow {
            kit::faint(ui, ABOUT);
        }
    });
    if narrow {
        let about = RichText::new(ABOUT).font(theme::regular(theme::SMALL));
        ui.add(Label::new(about.color(theme::Palette::of(ui).faint)).wrap());
    }
}

fn ask(app: &mut App, machines: Vec<Name>) {
    let action = Action::Update(machines.first().cloned());
    app.act(action, Request::Update { machines });
}

fn update_of(machine: &MachineInfo) -> Option<&Update> {
    machine.facts.as_ref()?.update.as_ref()
}

fn updating(machine: &MachineInfo) -> bool {
    matches!(update_of(machine), Some(Update::Running))
}

/// It is connected, but said nothing about itself.
pub fn too_old(machine: &MachineInfo) -> bool {
    machine.online && machine.facts.is_none()
}

fn describe(machine: &MachineInfo) -> Option<(String, Tone)> {
    let Some(facts) = &machine.facts else {
        let old = || ("murmur 0.1.1 or older".into(), Tone::Warn);
        return machine.online.then(old);
    };
    let version = format!("murmur {}", text::one_line(&facts.version, 40));
    Some(match &facts.update {
        Some(Update::Running) => (format!("{version}, updating"), Tone::Accent),
        Some(Update::Current) => (format!("{version}, the newest"), Tone::Good),
        Some(Update::Failed(failure)) => {
            let why = text::one_line(&failure.message, 120);
            (format!("{version}. Update failed: {why}"), Tone::Bad)
        }
        None => (version, Tone::Plain),
    })
}

/// Whether it can be started again: it was started with `murmur claude`.
pub fn can_restart(machine: &MachineInfo, agent: &AgentInfo) -> bool {
    let facts = machine.facts.as_ref().filter(|_| machine.online);
    facts.is_some_and(|facts| facts.restartable.contains(&agent.name))
}

pub fn restart(agent: &Address) -> Confirm {
    Confirm::act(
        format!("Restart {agent}?"),
        "Its Claude ends and starts again with the same options, and continues the \
         conversation. What it is doing right now is interrupted."
            .into(),
        "Restart agent",
        Action::Restart(agent.clone()),
        Request::RestartAgent {
            agent: agent.clone(),
        },
    )
}

/// What works for an agent right now, such as "2 Explore, 1 Plan".
pub fn subagents(machine: &MachineInfo, agent: &AgentInfo) -> Option<String> {
    let facts = machine.facts.as_ref().filter(|_| machine.online)?;
    let running = facts.subagents.get(&agent.name)?;
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for one in running {
        let kind = text::one_line(&one.kind, 40);
        match kinds.iter_mut().find(|(known, _)| *known == kind) {
            Some((_, count)) => *count += 1,
            None => kinds.push((kind, 1)),
        }
    }
    let kinds: Vec<_> = kinds
        .into_iter()
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect();
    (!kinds.is_empty()).then(|| kinds.join(", "))
}

/// The same with how long each has been running.
pub fn subagent_list(machine: &MachineInfo, agent: &AgentInfo) -> Vec<String> {
    let facts = machine.facts.as_ref().filter(|_| machine.online);
    let running = facts.and_then(|facts| facts.subagents.get(&agent.name));
    let line = |one: &murmur_proto::Subagent| {
        let kind = text::one_line(&one.kind, 40);
        format!("{kind} for {}", text::span(one.since, text::now()))
    };
    running.into_iter().flatten().map(line).collect()
}
