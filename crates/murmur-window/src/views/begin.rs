//! Starts a new lead, and says where that is allowed.

use eframe::egui::{Align, Layout, Ui, Vec2};
use murmur_core::{Address, Label};
use murmur_proto::{Leading, MachineInfo, Request, Status};

use super::{
    cards, lead,
    roles::{facts, own},
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Select, segmented},
    text,
    theme::{self, Tone},
};

const MEANS: &str = "When the lead is gone, you can then start a new Claude there from \
                     any screen, also from your phone. It uses your Claude plan. Nothing starts \
                     without you.";

/// Where a new lead is to start, as far as that was chosen.
#[derive(Default)]
pub struct Begin {
    machine: Option<Label>,
    /// `Some(None)` is an empty folder of murmur's own.
    folder: Option<Option<String>>,
}

fn may_start(machine: &MachineInfo) -> bool {
    facts(machine).is_some_and(|facts| facts.start_allowed)
}

/// Why nothing can be started on a machine, or `None`.
fn cannot_start(machine: &MachineInfo) -> Option<String> {
    let name = &machine.name;
    if !machine.online {
        return Some(format!("{name} is offline."));
    }
    if facts(machine).is_none() {
        return Some(format!("{name} needs a newer murmur."));
    }
    let place = match machine.is_this {
        true => "the room, under “New leads”".into(),
        false => {
            format!("murmur on {name}, on the page of this room, under “New leads”")
        }
    };
    let refused = format!("{name} does not allow it yet. Allow it once in {place}.");
    (!may_start(machine)).then_some(refused)
}

fn allow(app: &mut App, machine: &Label, allowed: bool) {
    let action = Action::AllowStart(machine.clone(), allowed);
    app.act(action, Request::AllowStart { allowed });
}

/// Starts a new one: on which machine, and in which folder.
pub fn show(
    app: &mut App,
    ui: &mut Ui,
    status: &Status,
    gone: &Address,
    is_main: bool,
    blocked: Option<&str>,
) {
    kit::text(ui, "Start a new one", theme::medium(theme::BODY), None);
    let reasons: Vec<_> = own(status).filter_map(cannot_start).collect();
    let fit: Vec<_> = own(status).filter(|machine| may_start(machine)).collect();
    let usual = status.roles.lead_on.as_ref().map(|usual| &usual.machine);
    let named = |name: Option<&Label>| fit.iter().find(|machine| Some(&machine.name) == name);
    let chosen = named(app.talk.cards.begin.machine.as_ref())
        .or_else(|| named(usual))
        .or(fit.first());
    let Some(machine) = chosen.copied() else {
        return nowhere(app, ui, status, &reasons, blocked);
    };
    let options: Vec<_> = fit
        .iter()
        .map(|other| {
            let about = match Some(&other.name) == usual {
                true => "New leads start here",
                false => "Is on and allows it",
            };
            (other.name.to_string(), about.to_owned())
        })
        .collect();
    let current = fit.iter().position(|other| other.name == machine.name);
    let name = machine.name.as_str();
    if let Some(index) = pick(ui, "Machine", name, &options, current, blocked) {
        app.talk.cards.begin = Begin {
            machine: fit.get(index).map(|machine| machine.name.clone()),
            folder: None,
        };
    }
    let folder = folder(app, ui, machine, gone, blocked);
    let label = format!("Start on {}", machine.name);
    let mut start = Button::new(&label).icon(icons::ROBOT).blocked(blocked);
    if is_main {
        start = start.primary();
    }
    let commands = match facts(machine).is_some_and(|facts| facts.asks_permission) {
        true => "Before it runs a command, it asks you here.",
        false => "It can read files and talk to your agents, but run no commands.",
    };
    let about = format!(
        "A new Claude starts there and leads from then on. It gets a summary of what was going \
         on. The old conversation stays where it was. It uses your Claude plan. {commands}{}",
        cards::needs_pin(app, &app.here())
    );
    if cards::press(ui, start, &about) {
        let machine = machine.name.clone();
        let action = Action::Start(machine.clone());
        app.act(action, Request::StartLead { machine, folder });
    }
    if !reasons.is_empty() {
        kit::note(ui, reasons.join(" "));
    }
}

/// No machine may do it yet.
fn nowhere(app: &mut App, ui: &mut Ui, status: &Status, reasons: &[String], blocked: Option<&str>) {
    kit::note(
        ui,
        "No machine of yours may start a Claude by itself yet. You have to allow that once.",
    );
    if !reasons.is_empty() {
        kit::note(ui, reasons.join(" "));
    }
    let local = own(status).find(|machine| machine.is_this && facts(machine).is_some());
    if let Some(local) = local {
        let label = format!("Allow it on {}", local.name);
        let button = Button::new(&label).icon(icons::CHECK).primary();
        let about = format!("{MEANS} You then still choose here whether to start one.");
        if cards::press(ui, button.blocked(blocked), &about) {
            allow(app, &local.name, true);
        }
    }
}

/// Only folders where agents worked, or an empty one. Returns the chosen one.
fn folder(
    app: &mut App,
    ui: &mut Ui,
    machine: &MachineInfo,
    gone: &Address,
    blocked: Option<&str>,
) -> Option<String> {
    let mut folders: Vec<Option<&str>> = vec![None];
    for agent in &machine.agents {
        let folder = Some(agent.folder.as_str());
        if !agent.folder.is_empty() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    let mut agents = machine.agents.iter();
    let last = agents.find(|agent| agent.name == gone.agent && machine.name == gone.machine);
    let wanted = match &app.talk.cards.begin.folder {
        Some(folder) => folder.as_deref(),
        None => last.map(|agent| agent.folder.as_str()),
    };
    let current = folders.iter().position(|folder| *folder == wanted);
    let current = current.unwrap_or(0);
    let options: Vec<_> = folders
        .iter()
        .map(|folder| match folder {
            None => (
                "An empty one".to_owned(),
                "A folder of murmur's own. Enough to lead others.".to_owned(),
            ),
            Some(path) => (last_part(path), text::one_line(path, 200)),
        })
        .collect();
    let word = options.get(current).map_or("", |(name, _)| name);
    let chosen = pick(ui, "Folder", word, &options, Some(current), blocked);
    let place = chosen.unwrap_or(current);
    let folder = folders.get(place).copied().flatten().map(str::to_owned);
    if chosen.is_some() {
        app.talk.cards.begin.folder = Some(folder.clone());
    }
    folder
}

fn last_part(path: &str) -> String {
    let mut parts = path.rsplit(['/', '\\']).filter(|part| !part.is_empty());
    text::one_line(parts.next().unwrap_or(path), 80)
}

/// A menu with its name before it.
fn pick(
    ui: &mut Ui,
    name: &str,
    word: &str,
    options: &[(String, String)],
    current: Option<usize>,
    blocked: Option<&str>,
) -> Option<usize> {
    kit::controls(ui, |ui| {
        let left = Layout::left_to_right(Align::Center);
        ui.allocate_ui_with_layout(Vec2::new(60.0, 18.0), left, |ui| {
            ui.set_width(60.0);
            let font = theme::regular(theme::BODY);
            kit::text(ui, name, font, Some(Tone::Plain));
        });
        let space = ui.available_width();
        let menu = Select {
            id: name,
            name: &format!("{name}: {word}"),
            word,
            width: if theme::is_small(ui) {
                space
            } else {
                space.min(320.0)
            },
            blocked,
        };
        menu.show(ui, options, current)
    })
}

/// Whether this machine may start one, and what the others said.
pub fn settings(app: &mut App, ui: &mut Ui, status: &Status) {
    let Some(this) = status.machines.iter().find(|machine| machine.is_this) else {
        return;
    };
    let title = format!("May start Claude on {}", this.name);
    let mut choice = |ui: &mut Ui| {
        let Some(facts) = facts(this) else {
            kit::faint(ui, "Not known yet");
            return;
        };
        let options = [(false, icons::PROHIBIT, "No"), (true, icons::ROBOT, "Yes")];
        if let Some(allowed) = segmented(ui, &options, Some(facts.start_allowed))
            && app.model.is_online()
        {
            allow(app, &this.name, allowed);
        }
    };
    if theme::is_small(ui) {
        kit::text(ui, title, theme::medium(theme::BODY), None);
        kit::controls(ui, choice);
    } else {
        kit::controls(ui, |ui| {
            kit::text(ui, title, theme::medium(theme::BODY), None);
            choice(ui);
        });
    }
    kit::note(ui, MEANS);
    for machine in own(status).filter(|machine| !machine.is_this) {
        let name = &machine.name;
        let line = cannot_start(machine).unwrap_or_else(|| {
            format!(
                "{name} allows it. Only there can you change it: open the page of this room in \
                 murmur on {name}, “New leads”."
            )
        });
        ui.horizontal_top(|ui| {
            kit::icon(ui, icons::LAPTOP, theme::ICON, Tone::Plain);
            kit::note(ui, line);
        });
    }
    if matches!(status.roles.leading, Leading::Waiting { .. }) {
        lead::card(app, ui, status);
    }
}
