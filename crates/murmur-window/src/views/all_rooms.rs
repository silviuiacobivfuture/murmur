//! All rooms of this machine, to create, join and open them. Only the one that
//! is shown is known in full, so opening one shows it.

use eframe::egui::{Align, Id, Layout, Ui};
use murmur_proto::{RoomBrief, RoomInfo, Status};

use super::{fields::setting, home, room_page};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button},
    look,
    overlays::room::What,
    people, text,
    theme::{self, Palette, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    if app.managing.is_open() {
        return room_page::show(app, ui, &status);
    }
    let small = theme::is_small(ui);
    let about = match small {
        true => "",
        false => "A room connects your machines and their agents",
    };
    super::header(app, ui, "Rooms", about, |app, ui| {
        edit_buttons(app, ui, small)
    });
    let mut opened = None;
    kit::column(ui, "rooms", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        // The status names no room if there is only one.
        let mut rooms = status.rooms.clone();
        if rooms.is_empty() {
            rooms.extend(room_of(&status));
        }
        for room in &rooms {
            if card(app, ui, room, rooms.len() > 1) {
                opened = Some(room.id.clone());
            }
        }
        kit::note(
            ui,
            "Most people need one room. Make another one to keep work apart, or to work with a \
             colleague.",
        );
        kit::note(
            ui,
            "An agent moves to another room with `/murmur move` in its Claude Code session.",
        );
        kit::card(ui, |ui| defaults(app, ui));
        ui.add_space(home::AFTER);
    });
    if let Some(room) = opened {
        app.open_room(ui.ctx(), &room);
    }
}

/// From the right end.
fn edit_buttons(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let blocked = app.model.blocked();
    let mut new = Button::new("New room").icon(icons::PLUS).primary();
    let mut join = Button::new("Join a room").icon(icons::SIGN_IN);
    if icon_only {
        new = new.icon_only().tip("New room");
        join = join.icon_only().tip("Join a room");
    }
    if ui.add(new.blocked(blocked)).clicked() {
        app.edit_room(What::Create);
    }
    if ui.add(join.blocked(blocked)).clicked() {
        app.edit_room(What::Join);
    }
}

/// Where this machine is in no room yet.
pub fn begin(app: &mut App, ui: &mut Ui) {
    let blocked = app.model.blocked();
    ui.vertical_centered(|ui| {
        let create = Button::new("Create a room").primary().blocked(blocked);
        if ui.add(create).clicked() {
            app.edit_room(What::Create);
        }
        if ui
            .add(Button::new("Join a room").blocked(blocked))
            .clicked()
        {
            app.edit_room(What::Join);
        }
        super::places::accept(app, ui);
    });
}

fn room_of(status: &Status) -> Option<RoomInfo> {
    let name = status.room.clone()?;
    let machines = &status.machines;
    let agents = machines.iter().filter(|machine| machine.is_this);
    let agents = agents.flat_map(|machine| &machine.agents);
    Some(RoomInfo {
        id: String::new(),
        name,
        agents: agents.map(|agent| agent.name.clone()).collect(),
        machines: machines.len(),
        online: machines.iter().filter(|machine| machine.online).count(),
        waiting: 0,
        is_shown: true,
        is_own: true,
        owner: None,
        has_page: false,
        pin_set: Some(status.pin_set),
        is_ready: Some(status.settings.lacks.is_empty()),
        brief: Some(RoomBrief {
            lead: status.lead.clone(),
            approval: status.settings.approval,
            tasks: status.settings.tasks,
            net: status.net.clone(),
        }),
    })
}

pub fn machines(all: usize, online: usize) -> String {
    let all = text::plural(all as u64, "machine", "machines");
    format!("{all}, {online} online")
}

/// How many machines are in a room.
fn online(room: &RoomInfo) -> String {
    machines(room.machines, room.online)
}

/// How the room works, as far as this machine knows it.
fn in_short(app: &App, room: &RoomInfo) -> Option<String> {
    let brief = room.brief.as_ref()?;
    let lead = match &brief.lead {
        Some(lead) if room.is_shown => app.model.title(lead),
        Some(lead) => lead.agent.to_string(),
        None => "nobody".into(),
    };
    let approval = brief.approval.map(|policy| look::policy(policy).word);
    let approval = approval.unwrap_or_else(|| "not set".into());
    let tasks = if brief.tasks { "on" } else { "off" };
    let net = brief.net.as_ref();
    let net = net.map_or("any network".into(), |net| format!("only on {net}"));
    Some(format!(
        "Lead: {lead} · Approvals: {approval} · Tasks: {tasks} · {net}"
    ))
}

/// Its states, from the first to the last.
fn states(room: &RoomInfo, is_one_of_many: bool) -> Vec<(&'static str, String, Tone)> {
    let mut all = Vec::new();
    match room.is_ready {
        Some(true) => all.push((icons::CHECK_CIRCLE, "Ready".into(), Tone::Good)),
        Some(false) => all.push((icons::WARNING, "Not ready".into(), Tone::Warn)),
        None => {}
    }
    match room.pin_set {
        Some(true) => all.push((icons::LOCK, "PIN".into(), Tone::Plain)),
        Some(false) => all.push((icons::LOCK_OPEN, "No PIN".into(), Tone::Warn)),
        None => {}
    }
    if room.waiting > 0 {
        let waiting = format!("{} waiting", room.waiting);
        all.push((icons::BELL_RINGING, waiting, Tone::Warn));
    }
    if room.is_shown && is_one_of_many {
        all.push((icons::CHECK, "Shown".into(), Tone::Plain));
    }
    all
}

fn card(app: &App, ui: &mut Ui, room: &RoomInfo, is_one_of_many: bool) -> bool {
    let mark = people::mark(room);
    let names: Vec<_> = room.agents.iter().map(|name| name.as_str()).collect();
    let agents = match names.is_empty() {
        true => "No agents of this machine".into(),
        false => format!("Agents here: {}", text::one_line(&names.join(", "), 120)),
    };
    // Below this the badges take the place of the text beside them.
    let small = theme::is_small(ui) || ui.available_width() < 720.0;
    let states = states(room, is_one_of_many);
    let mut lines = match small {
        true => vec![online(room), agents],
        false => vec![format!("{} · {agents}", online(room))],
    };
    let brief = in_short(app, room);
    match brief {
        // Beside each other there is no room for all of it.
        Some(brief) if small => match brief.split_once(" · Tasks") {
            Some((first, rest)) => lines.extend([first.to_owned(), format!("Tasks{rest}")]),
            None => lines.push(brief),
        },
        brief => lines.extend(brief),
    }
    let mut name = vec![format!("Open {}", room.name)];
    name.push(mark.clone().unwrap_or_else(|| "yours".into()));
    name.extend(states.iter().map(|(_, word, _)| word.clone()));
    name.extend(lines.iter().cloned());
    let badges = if small { 26.0 } else { 0.0 };
    let line = kit::CardRow {
        id: Id::unique(("room", &room.id)),
        height: 22.0 + 20.0 * lines.len() as f32 + badges,
        name: &name.join(", "),
        blocked: app.cannot_go(&room.id),
    };
    let pressed = line.show(ui, |ui| {
        let glyph = match mark {
            Some(_) => Palette::of(ui).guest,
            None => Palette::of(ui).soft,
        };
        kit::text_in(ui, icons::STACK, theme::icon(theme::ICON_CARD), glyph);
        kit::right(ui, |ui| {
            if !small {
                for (glyph, word, tone) in states.iter().rev() {
                    kit::badge(ui, glyph, word, *tone);
                }
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::line(ui, 22.0, |ui| {
                    kit::heading(ui, room.name.as_str());
                    match &mark {
                        Some(mark) => {
                            let guest = Palette::of(ui).guest;
                            kit::text_in(ui, mark, theme::medium(theme::SMALL), guest)
                        }
                        None => kit::faint(ui, "yours"),
                    };
                });
                if small {
                    kit::line(ui, 24.0, |ui| {
                        for (glyph, word, tone) in &states {
                            kit::badge(ui, glyph, word, *tone);
                        }
                    });
                }
                for line in lines {
                    kit::text(ui, line, theme::regular(theme::SMALL), Some(Tone::Plain));
                }
            });
        });
    });
    pressed.clicked()
}

/// What the next room begins with. It is set in the settings.
fn defaults(app: &mut App, ui: &mut Ui) {
    let word = |is_set: bool| if is_set { "set" } else { "not set" };
    let about = match app.loaded.defaults() {
        Some(Ok(now)) => {
            let (password, pin) = (word(now.password), word(now.pin));
            format!("Password: {password} · PIN: {pin}")
        }
        Some(Err(_)) => "Not known".into(),
        None => "Asking".into(),
    };
    let open = setting(ui, "Defaults for new rooms", &about, |ui| {
        let open = Button::new("Settings").named("Open the settings");
        ui.add(open.icon(icons::GEAR)).clicked()
    });
    if open {
        app.go(View::Settings);
    }
}
