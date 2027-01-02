//! The page of one machine: how busy it is, what fills its disks, which agents load it,
//! its terminals and its settings. One of another Human shows only its agents.

mod afar;
mod afar_more;
mod agents;
mod blocks;
mod disk;
mod graph;
mod load;
mod moved;
mod parts;
mod settings;
mod specs;
mod terminal;

pub(super) use self::{
    afar::ON_OFF,
    afar_more::hotkeys,
    settings::{choice, row},
};

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::MachineInfo;

use super::{fleet, machines};
use crate::{
    app::{App, View},
    control, icons,
    kit::{self, Button, Part, icon_button},
    logs::Tab,
    machines::Silent,
    overlays::{Overlay, failure_lines, pin::PinPrompt},
    people, text,
    theme::{self, Tone},
};

const PARTS: [Part<'static>; 6] = [
    part("load", icons::LIGHTNING, "Load"),
    part("disk", icons::STACK, "Disk"),
    part("agents", icons::ROBOT, "Agents and programs"),
    part("terminal", icons::KEYBOARD, "Terminal"),
    part("about", icons::DESKTOP, "What it is"),
    part("settings", icons::GEAR, "Settings"),
];

const fn part(id: &'static str, glyph: &'static str, title: &'static str) -> Part<'static> {
    Part {
        id,
        glyph,
        title,
        folded: None,
    }
}

/// Those that a machine has which tells nothing now. Why is said once, in the first one.
const QUIET: [Part<'static>; 3] = [
    part("load", icons::LIGHTNING, "Load"),
    part("agents", icons::ROBOT, "Agents and programs"),
    part("settings", icons::GEAR, "Settings"),
];

fn tells(app: &App, machine: &MachineInfo) -> bool {
    let known = app.gauges(machine.id);
    let is_failed = known.is_some_and(|known| known.failure.is_some());
    let has_values = known.is_some_and(|known| known.live.is_some());
    has_values || app.silent(machine).is_none() && !is_failed
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let open = app.machines.open.and_then(|id| app.model.machine(id));
    let Some(machine) = open.cloned() else {
        head(app, ui, None);
        kit::empty(
            ui,
            icons::DESKTOP,
            "This machine left the room",
            "Its agents and messages are in the history.",
        );
        ui.vertical_centered(|ui| {
            if ui.add(Button::new("All machines")).clicked() {
                app.go(View::Machines);
            }
        });
        return;
    };
    head(app, ui, Some(&machine));
    if let Some(name) = people::other(&machine) {
        kit::column(ui, "machine", theme::WIDEST, |ui| {
            kit::note(ui, format!("Only {name} sees how busy this machine is."));
            let words = format!("Only {name} decides about policies, restarts and updates here.");
            kit::note(ui, words);
            agents::theirs(app, ui, &machine);
        });
        return;
    }
    let name = page_name(&machine);
    let is_told = tells(app, &machine);
    let parts: &[Part] = if is_told { &PARTS } else { &QUIET };
    let mut parts = parts.to_vec();
    if let Some(moved) = moved::of(&machine) {
        // First while something waits, and else among the last ones.
        let (at, glyph) = match moved.open().count() {
            0 => (parts.len() - 1, icons::CHECK_CIRCLE),
            _ => (0, icons::WARNING),
        };
        parts.insert(at, part("moved", glyph, "After the update"));
    }
    kit::sections(ui, &name, &parts, |ui, part| {
        ui.spacing_mut().item_spacing.y = 8.0;
        match part {
            "load" => load::show(app, ui, &machine),
            "disk" if !silent(app, ui, &machine) => disk::show(app, ui, &machine),
            "agents" => agents::show(app, ui, &machine),
            "terminal" if !silent(app, ui, &machine) => terminal::show(app, ui, &machine),
            "moved" => moved::show(app, ui, &machine),
            "about" => specs::show(app, ui, &machine),
            "settings" => settings::show(app, ui, &machine),
            _ => {}
        }
        ui.add_space(12.0);
    });
}

/// Under which name the page keeps its place, which stays if the machine is renamed.
fn page_name(machine: &MachineInfo) -> String {
    format!("machine {:?}", machine.id)
}

fn head(app: &mut App, ui: &mut Ui, machine: Option<&MachineInfo>) {
    kit::line(ui, 48.0, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        let Some(machine) = machine else {
            kit::text(ui, "Machine", theme::bold(theme::PAGE), None);
            return;
        };
        kit::right(ui, |ui| {
            machines::machine_menu(app, ui, machine);
            if !machine.is_foreign {
                let tip = "What murmur did on this machine";
                let mut button = Button::new("Log").icon(icons::CLOCK).tip(tip);
                if theme::is_small(ui) {
                    button = button.icon_only();
                }
                if ui.add(button).clicked() {
                    let tab = if machine.online {
                        Tab::Events
                    } else {
                        Tab::Machines
                    };
                    app.open_log(tab, Some(machine.name.clone()));
                }
            }
            if machine.online && !machine.is_foreign && tells(app, machine) {
                let mut button = Button::new("Terminal").icon(icons::KEYBOARD);
                if theme::is_small(ui) {
                    button = button.icon_only().tip("Terminal");
                }
                if ui.add(button.named("Go to the terminal")).clicked() {
                    kit::go_to(ui.ctx(), &page_name(machine), "terminal");
                }
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    kit::line(ui, 28.0, |ui| {
                        people::named(ui, machine, theme::bold(theme::PAGE), 0.0);
                    });
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, state_words(machine), small, Some(Tone::Plain));
                });
            });
        });
    });
}

fn state_words(machine: &MachineInfo) -> String {
    let state = if machine.online { "Online" } else { "Offline" };
    let version = machine.facts.as_ref();
    let version = version.map(|facts| format!("murmur {}", text::one_line(&facts.version, 40)));
    let this = machine.is_this.then(|| "this machine".to_owned());
    let all = [Some(state.to_owned()), this, version];
    all.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// Says why there is nothing to see, with the way on. Returns false if there is
/// something.
fn silent(app: &mut App, ui: &mut Ui, machine: &MachineInfo) -> bool {
    let blocked = app.model.blocked();
    match app.silent(machine) {
        Some(Silent::Locked) => {
            kit::badge(ui, icons::LOCK, "Locked", Tone::Plain);
            let words = "Names of files and programs can say much, so this needs your PIN.";
            kit::note(ui, words);
            let unlock = Button::new("Unlock").icon(icons::LOCK_OPEN).primary();
            if ui.add(unlock.blocked(blocked)).clicked() {
                app.overlay = Some(Overlay::Pin(PinPrompt::unlock()));
            }
            return true;
        }
        Some(Silent::Offline) => {
            kit::badge(ui, icons::WIFI_SLASH, "Offline", Tone::Plain);
            kit::note(
                ui,
                format!(
                    "{} cannot be reached now. Switch it on, and this page goes on by itself.",
                    machine.name
                ),
            );
            return true;
        }
        Some(Silent::Theirs) => return true,
        None => {}
    }
    let known = app.gauges(machine.id);
    let Some(failure) = known.and_then(|known| known.failure.clone()) else {
        return false;
    };
    if failure.code == "machine.outdated" {
        kit::badge(ui, icons::WARNING, "Needs a newer murmur", Tone::Warn);
        let words = format!(
            "murmur on {} is too old to tell about itself.",
            machine.name
        );
        kit::note(ui, words);
        fleet::update_button(app, ui, machine);
        fleet::too_old_part(app, ui, machine);
        return true;
    }
    failure_lines(ui, &failure);
    // That error has its own button.
    let needs_login = failure.code == control::NEEDS_LOGIN[0];
    let again = Button::new("Try again").icon(icons::ARROWS_CLOCKWISE);
    if !needs_login && ui.add(again.blocked(blocked)).clicked() {
        app.retry_machine(machine.id);
    }
    true
}

/// A name with its value at the right, and more about it beside the name.
fn detail(ui: &mut Ui, name: &str, about: &str, value: &str) {
    kit::line(ui, 28.0, |ui| {
        kit::right(ui, |ui| {
            kit::text(ui, value, theme::medium(theme::BODY), None);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = text::one_line(name, 80);
                kit::text(ui, name, theme::regular(theme::BODY), None);
                let small = theme::regular(theme::SMALL);
                kit::text(ui, about, small, Some(Tone::Plain));
            });
        });
    });
}

fn title(ui: &mut Ui, words: &str) {
    kit::text(ui, words, theme::medium(theme::BODY), None);
}
