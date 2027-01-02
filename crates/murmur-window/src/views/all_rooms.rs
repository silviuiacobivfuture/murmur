//! All rooms of this machine, to create, join and open them. Only the one that
//! is shown is known in full, so opening one shows it.

use eframe::egui::{Align, Id, Label, Layout, Ui, text::LayoutJob};
use murmur_proto::{RoomBrief, RoomInfo, Status};

use super::{around, home, map, room_page, shared};
use crate::{
    app::App,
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
    let small = theme::is_narrow(ui.ctx());
    super::header(app, ui, "Rooms", "", |app, ui| edit_buttons(app, ui, small));
    let mut opened = None;
    kit::column(ui, "rooms", f32::INFINITY, |ui| {
        let width = ui.available_width().min(theme::WIDEST);
        home::column(ui, width, |ui| {
            list(app, ui, &status, &mut opened);
            shared::places::rows(app, ui, true);
            around::part(app, ui);
        });
        // It has the whole width.
        ui.spacing_mut().item_spacing.y = 8.0;
        map::show(app, ui);
    });
    if let Some(room) = opened {
        app.open_room(ui.ctx(), &room);
    }
}

fn list(app: &mut App, ui: &mut Ui, status: &Status, opened: &mut Option<String>) {
    let small = theme::is_narrow(ui.ctx());
    ui.spacing_mut().item_spacing.y = 12.0;
    // The status names no room if there is only one.
    let mut rooms = status.rooms.clone();
    if rooms.is_empty() {
        rooms.extend(room_of(status));
    }
    for room in &rooms {
        // Beside the card, which is a button itself.
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            let start = format!("New agent in {}", room.name);
            let blocked = app.model.blocked().or(app.cannot_go(&room.id));
            if kit::icon_button_if(ui, icons::PLUS, &start, blocked).clicked() {
                app.new_agent_in(ui.ctx(), &room.id);
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                if card(app, ui, room, rooms.len() > 1) {
                    *opened = Some(room.id.clone());
                }
            });
        });
    }
    kit::note(
        ui,
        "Most people need one room. Make another one to keep work apart, or to work with a \
             colleague.",
    );
    if rooms.len() > 1 {
        let words = match small {
            true => "To move an agent, hold it for a moment and drag it to another room.",
            false => "To move an agent, drag it to another room, or press M.",
        };
        kit::note(ui, words);
    }
    ui.add_space(6.0 * home::AFTER);
}

/// From the right end.
fn edit_buttons(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let blocked = app.model.blocked();
    let mut new = Button::new("New room").icon(icons::PLUS);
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

/// Where this machine is in no room, and its daemon is too old to say what is next.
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
        has_plane: false,
        pin_set: Some(status.pin_set),
        is_ready: Some(status.settings.lacks.is_empty()),
        brief: Some(RoomBrief {
            lead: status.lead.clone(),
            approval: status.settings.approval,
            tasks: status.settings.tasks,
            net: status.net.clone(),
        }),
        members: Vec::new(),
    })
}

/// The one that is shown, and how many more there are.
pub fn in_short(app: &App) -> String {
    let name = app.room_called(&app.here());
    match app.rooms().len().saturating_sub(1) {
        0 => name,
        more => format!("{name} and {more} more"),
    }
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
fn works(app: &App, room: &RoomInfo) -> Option<String> {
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

/// How many agents are in it. A daemon with 0.7 tells only those of this machine.
fn agents(app: &App, room: &RoomInfo) -> String {
    let count = match (room.is_shown, room.members.is_empty()) {
        (true, _) => app.model.agents().count(),
        (_, false) => room.members.iter().map(|one| one.agents.len()).sum(),
        _ if room.agents.is_empty() => return "No agent on this machine".into(),
        _ => {
            let own = text::plural(room.agents.len() as u64, "agent", "agents");
            return format!("{own} on this machine");
        }
    };
    match count {
        0 => "No agent yet".into(),
        count => text::plural(count as u64, "agent", "agents"),
    }
}

fn card(app: &App, ui: &mut Ui, room: &RoomInfo, is_one_of_many: bool) -> bool {
    let mark = people::mark(room);
    let agents = agents(app, room);
    let states = states(room, is_one_of_many);
    let mut lines = vec![format!("{} · {agents}", online(room))];
    lines.extend(works(app, room));
    let mut name = vec![format!("Open {}", room.name)];
    name.push(mark.clone().unwrap_or_else(|| "yours".into()));
    name.extend(states.iter().map(|(_, word, _)| word.clone()));
    name.extend(lines.iter().cloned());
    let color = Palette::of(ui).soft;
    // Beside the icon and the caret. Each takes two lines at most.
    let width = ui.available_width() - 2.0 * (theme::ICON_CARD + 12.0);
    let lines = lines.into_iter().map(|line| {
        let mut job = LayoutJob::simple(line, theme::regular(theme::SMALL), color, width);
        job.wrap.max_rows = 2;
        ui.painter().layout_job(job)
    });
    let lines: Vec<_> = lines.collect();
    let text: f32 = lines.iter().map(|line| line.size().y + 2.0).sum();
    let marks = states
        .iter()
        .map(|(glyph, word, _)| kit::badge_width(ui, glyph, word) + 12.0);
    let rows = (marks.sum::<f32>() - 12.0) / width.max(1.0);
    // A word that does not fit goes to the next line whole.
    let badges = match states.is_empty() {
        true => 0.0,
        false if rows <= 1.0 => 24.0,
        false => 48.0,
    };
    let line = kit::CardRow {
        id: Id::unique(("room", &room.id)),
        height: 24.0 + text + badges,
        name: &name.join(", "),
        blocked: app.cannot_go(&room.id),
    };
    let pressed = line.show(ui, |ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        let glyph = match mark {
            Some(_) => Palette::of(ui).guest,
            None => Palette::of(ui).soft,
        };
        kit::text_in(ui, icons::STACK, theme::icon(theme::ICON_CARD), glyph);
        kit::right(ui, |ui| {
            kit::leads(ui);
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
                for line in lines {
                    ui.add(Label::new(line));
                }
                ui.horizontal_wrapped(|ui| {
                    ui.set_min_height(badges.min(24.0));
                    for (glyph, word, tone) in &states {
                        kit::badge(ui, glyph, word, *tone);
                    }
                });
            });
        });
    });
    pressed.clicked()
}
