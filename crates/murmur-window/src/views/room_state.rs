//! How a room is, at the top of its page, before anything is opened. Each line is
//! about one thing, and changes it or leads to it.

use eframe::egui::{Align, Layout, Ui, vec2};
use murmur_proto::{Lack, Status};

use super::{all_rooms, room_page, room_pin, room_ready, room_tasks};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    look,
    overlays::room::What,
    people, text,
    theme::{self, Tone},
};

/// How wide the names of the lines are.
const NAMES: f32 = 104.0;

/// What each is for and when it is typed, in the words of the guide. Said only here.
fn password_or_pin(ui: &mut Ui) {
    for line in [
        "The PIN proves that you decide, and not a program. You type it when you decide \
         something. If you forget the PIN, set a new one with the password.",
        "The password lets a machine into the room as yours. You type it when you add a machine.",
    ] {
        kit::note(ui, line);
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::card(ui, |ui| {
        ready(app, ui, status);
        kit::divider(ui);
        lead(app, ui, status);
        kit::divider(ui);
        agents(app, ui, status);
        kit::divider(ui);
        machines(ui, status);
        kit::divider(ui);
        room_pin::show(app, ui, status.pin_set);
        kit::divider(ui);
        password(app, ui);
        password_or_pin(ui);
        kit::divider(ui);
        room_tasks::approvals(app, ui, &status.settings);
        kit::divider(ui);
        tasks(ui, status);
        kit::divider(ui);
        net(ui, status);
    });
}

/// One line: its name, how it is, and at the right end what changes it.
pub fn line(ui: &mut Ui, name: &str, state: impl FnOnce(&mut Ui), controls: impl FnOnce(&mut Ui)) {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            controls(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let left = ui.cursor().left();
                kit::text(ui, name, theme::medium(theme::BODY), None);
                let used = ui.cursor().left() - left;
                if !theme::is_small(ui) && used < NAMES {
                    ui.allocate_space(vec2(NAMES - used, 1.0));
                }
                state(ui);
            });
        });
    });
}

fn leads(ui: &mut Ui, status: &Status, (to, name): (&'static str, &str)) {
    if ui.add(Button::new("Show").named(name)).clicked() {
        kit::go_to(ui.ctx(), &room_page::name_of(status), to);
    }
}

fn ready(app: &mut App, ui: &mut Ui, status: &Status) {
    let lacks = &status.settings.lacks;
    let needs_worker = lacks.contains(&Lack::Worker);
    line(
        ui,
        "State",
        |ui| {
            match lacks.is_empty() {
                true => kit::badge(ui, icons::CHECK_CIRCLE, "Ready", Tone::Good),
                false => kit::badge(ui, icons::WARNING, "Not ready", Tone::Warn),
            };
        },
        |ui| {
            if needs_worker {
                room_ready::choose_worker(app, ui, status);
            }
        },
    );
    if lacks.is_empty() {
        kit::note(ui, "It has a lead and at least one worker.");
        return;
    }
    for lack in lacks {
        kit::note(
            ui,
            match lack {
                Lack::Lead => "It needs a lead, which splits up the work and gives it out.",
                Lack::Worker => {
                    "It needs a worker, which does the tasks. The lead does not count as one."
                }
            },
        );
    }
    kit::note(ui, "Until then the lead gives out no tasks. You still can.");
}

fn lead(app: &mut App, ui: &mut Ui, status: &Status) {
    let lead = status.lead.as_ref();
    let named = lead.map(|lead| app.model.named_fully(lead));
    let found = lead.and_then(|lead| app.model.agent(lead));
    let found = found.map(|(machine, agent)| (machine.clone(), agent.status));
    line(
        ui,
        "Lead",
        |ui| {
            let Some(named) = &named else {
                kit::faint(ui, "Nobody");
                return;
            };
            kit::agent_name(ui, named, theme::bold(theme::BODY), "");
            if let Some((machine, status)) = &found {
                let look = look::agent(*status, machine.online);
                kit::badge(ui, look.icon, &look.word, look.tone);
                people::badge(ui, machine);
            }
        },
        |ui| {
            let words = match lead {
                Some(_) => ("Change", "Change the lead"),
                None => ("Choose the lead", "Choose the lead"),
            };
            room_ready::choose_lead(app, ui, words.0, words.1, lead);
        },
    );
}

fn agents(app: &mut App, ui: &mut Ui, status: &Status) {
    let count: usize = status.machines.iter().map(|one| one.agents.len()).sum();
    let words = match count {
        0 => "None yet".into(),
        count => text::plural(count as u64, "agent", "agents"),
    };
    line(
        ui,
        "Agents",
        |ui| {
            kit::text(ui, words, theme::regular(theme::BODY), None);
        },
        |ui| room_ready::add_agents(app, ui),
    );
}

fn machines(ui: &mut Ui, status: &Status) {
    let online = status.machines.iter().filter(|one| one.online).count();
    let words = all_rooms::machines(status.machines.len(), online);
    line(
        ui,
        "Machines",
        |ui| {
            kit::text(ui, words, theme::regular(theme::BODY), None);
        },
        |ui| leads(ui, status, ("people", "Show the people and machines")),
    );
}

fn password(app: &mut App, ui: &mut Ui) {
    let fixed = room_page::fixed(app);
    line(
        ui,
        "Password",
        |ui| {
            kit::badge(ui, icons::CHECK, "Set", Tone::Plain);
        },
        |ui| {
            let change = Button::new("Change").named("Change the password");
            if ui.add(change.blocked(fixed.as_deref())).clicked() {
                app.edit_room(What::Password);
            }
        },
    );
}

/// Whether agents work on tasks, in a few words.
fn tasks(ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    let words = match (&status.plane, now.tasks) {
        (None, _) => "Off, Plane is not connected".into(),
        (_, false) => "Off".into(),
        (_, true) => {
            let count = now.projects.len() as u64;
            format!("On, {}", text::plural(count, "project", "projects"))
        }
    };
    line(
        ui,
        "Tasks",
        |ui| {
            kit::text(ui, words, theme::regular(theme::BODY), None);
        },
        |ui| leads(ui, status, ("tasks", "Show the tasks and projects")),
    );
}

/// Where the room works.
pub fn net_words(status: &Status) -> String {
    match &status.net {
        Some(net) => format!("Only on {net}"),
        None => "On any network".into(),
    }
}

fn net(ui: &mut Ui, status: &Status) {
    line(
        ui,
        "Network",
        |ui| {
            kit::text(ui, net_words(status), theme::regular(theme::BODY), None);
        },
        |ui| leads(ui, status, ("nets", "Show the networks")),
    );
}
