//! How a room is, at the top of its page, before anything is opened. Each line is
//! about one thing, and changes it or leads to it.

use eframe::egui::{Align, Id, Layout, Ui, vec2};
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

/// How high each line is.
const HEIGHT: f32 = 48.0;

/// What the lines mean, for whom asks. The password and the PIN are explained in the
/// words of the guide, and only here.
fn what_is_this(ui: &mut Ui, has_pin: bool) {
    let id = Id::unique("what is this");
    let mut is_open = ui.data(|data| data.get_temp(id)).unwrap_or(false);
    if ui.add(Button::new("What is this?")).clicked() {
        is_open = !is_open;
        ui.data_mut(|data| data.insert_temp(id, is_open));
    }
    if !is_open {
        return;
    }
    let lines = [
        "A room is ready if it has a lead and at least one worker.",
        "The PIN proves that you decide, and not a program. You type it when you decide \
         something. If you forget the PIN, set a new one with the password.",
        "Your murmur password is the same for all your rooms and machines. You type it to log in, and once on each new machine.",
        "Approvals are only for messages between your agents. More freedom needs your PIN, and \
         you see first what would pass.",
    ];
    for line in lines {
        kit::note(ui, line);
    }
    if has_pin {
        kit::note(
            ui,
            "murmur asks for the PIN once before you write messages, allow messages or change \
             settings. The window locks again after 10 minutes without input, or with the key L. \
             Notifications cannot allow a message.",
        );
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ready(app, ui, status);
        lead(app, ui, status);
        agents(app, ui, status);
        machines(ui, status);
        room_pin::show(app, ui, status.pin_set);
        password(app, ui);
        room_tasks::approvals(app, ui, &status.settings);
        tasks(ui, status);
        net(ui, status);
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 12.0;
        what_is_this(ui, status.pin_set);
    });
}

/// Said below a line while something is wrong there.
pub fn wrong(ui: &mut Ui, words: &str) {
    kit::note(ui, words);
    ui.add_space(8.0);
}

/// One line: its name, how it is, and at the right end what changes it.
pub fn line(ui: &mut Ui, name: &str, state: impl FnOnce(&mut Ui), controls: impl FnOnce(&mut Ui)) {
    kit::line(ui, HEIGHT, |ui| {
        kit::right(ui, |ui| {
            controls(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let left = ui.cursor().left();
                kit::text(ui, name, theme::medium(theme::BODY), None);
                let used = ui.cursor().left() - left;
                if used < NAMES {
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
        return;
    }
    for lack in lacks {
        wrong(
            ui,
            match lack {
                Lack::Lead => "It needs a lead, which splits up the work and gives it out.",
                Lack::Worker => {
                    "It needs a worker, which does the tasks. The lead does not count as one."
                }
            },
        );
    }
    wrong(ui, "Until then the lead gives out no tasks. You still can.");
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
