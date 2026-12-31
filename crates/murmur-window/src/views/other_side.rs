//! Whom a conversation is with: how that agent is, where it works, and what can
//! be done with it besides writing.

use eframe::egui::Ui;
use murmur_core::Recipient;

use super::{fleet, machines, starts};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Entry},
    look, moving,
    overlays::{Overlay, moving::MoveSheet, rename::Rename},
    people, text,
    theme::{self, Tone},
    whose::Named,
};

/// What a tooltip in the overview says, for those who have no mouse.
pub fn whereabouts(app: &App, ui: &mut Ui, with: &Recipient, alone: bool) {
    let Recipient::Agent(address) = with else {
        return;
    };
    let mut about = Vec::new();
    let named = app.model.named(address);
    let has_name = named.place.is_some_and(|place| place.agent.is_some());
    if alone && !has_name && named.title != address.agent.as_str() {
        about.push(with.to_string());
    }
    if let Some((machine, agent)) = app.model.agent(address) {
        about.extend(super::overview::place_of(app, address, agent));
        let running = super::fleet::subagents(machine, agent);
        about.extend(running.map(|running| format!("Subagents: {running}")));
    }
    if !about.is_empty() {
        // It belongs to the title.
        ui.add_space(if theme::is_small(ui) { -4.0 } else { -10.0 });
        kit::details(ui, about.join(" · "));
    }
}

/// On a small window: the name, and below it how it is and where.
pub fn title(app: &mut App, ui: &mut Ui, with: &Recipient, named: &Named) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let font = theme::bold(theme::TITLE);
        kit::text(ui, &named.title, font, None).on_hover_text(&named.title);
        kit::line(ui, 18.0, |ui| {
            about(app, ui, with);
            let is_room = ui.available_width() > 64.0;
            if let Some(place) = named.place.as_ref().filter(|_| is_room) {
                kit::place_mark(ui, place);
            }
        });
    });
}

/// Who is on the other side right now.
pub fn about(app: &mut App, ui: &mut Ui, with: &Recipient) {
    match with {
        Recipient::Agent(address) => {
            if let Some((machine, agent)) = app.model.agent(address) {
                let look = look::agent_of(machine, agent);
                kit::badge(ui, look.icon, &look.word, look.tone);
                people::badge(ui, machine);
            } else {
                kit::badge(ui, icons::WARNING, "Not enabled now", Tone::Warn);
            }
        }
        Recipient::Group(name) => {
            let label = text::plural(app.model.count_in(name) as u64, "agent", "agents");
            let agents = Button::new(&label).icon(icons::USERS_THREE);
            if ui.add(agents.tip(&app.model.about_group(name))).clicked() {
                app.open_section(ui.ctx(), "agents");
            }
        }
    }
}

/// What an entry of the menu does.
enum Does {
    Open(Box<Overlay>),
    Remove,
    Run(starts::Does),
}

/// What can be done besides writing.
pub fn menu(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let blocked = app.model.blocked();
    let found = match with {
        Recipient::Agent(who) => app.model.agent(who).map(|found| (who, found)),
        Recipient::Group(_) => None,
    };
    let theirs = found.and_then(|(_, (machine, _))| people::theirs(machine));
    let own = blocked.or(theirs.as_deref());
    let mut entries = Vec::new();
    let mut does = Vec::new();
    let starts = found.map_or_else(Vec::new, |(_, (machine, agent))| {
        starts::Does::all(starts::runs(machine, agent))
    });
    let mut add = |[glyph, name, about]: [&'static str; 3], blocked, what| {
        entries.push(Entry {
            glyph,
            name,
            about,
            blocked,
        });
        does.push(what);
    };
    if let Some((who, (machine, agent))) = found {
        let about = "Its conversation, roles and settings stay.";
        let rename = Overlay::Rename(Rename::agent(machine, agent));
        add(
            [icons::PENCIL_SIMPLE, "Rename", about],
            own,
            Does::Open(Box::new(rename)),
        );
        let moves = Overlay::Move(Box::new(MoveSheet::new(Some(who.clone()), None)));
        add(
            [icons::STACK, moving::MOVE, moving::MOVE_ABOUT],
            own.or(app.has_one_room()),
            Does::Open(Box::new(moves)),
        );
        if fleet::can_restart(machine, agent) {
            let about = "Its Claude continues the conversation.";
            let restart = Overlay::Confirm(fleet::restart(who));
            add(
                [icons::ARROWS_CLOCKWISE, "Restart", about],
                blocked,
                Does::Open(Box::new(restart)),
            );
        }
    }
    for (what, words) in starts {
        add(words, blocked, Does::Run(what));
    }
    if app.model.sorted.thread(with).is_some() {
        let about = "It comes back with a new message.";
        add(
            [icons::TRASH, "Remove conversation", about],
            blocked,
            Does::Remove,
        );
    }
    if let Some((_, (machine, agent))) = found {
        let is_leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
        let leaving = is_leaving.then_some("murmur removes it when its machine is back");
        let about = "Its Claude keeps running and can join again.";
        let dismiss = Overlay::Confirm(machines::dismiss(machine, &agent.name));
        let words = [icons::TRASH, "Remove from the room", about];
        add(words, own.or(leaving), Does::Open(Box::new(dismiss)));
    }
    if entries.is_empty() {
        return;
    }
    let chosen = kit::action_menu(ui, "talk menu", &format!("More for {with}"), &entries);
    match chosen.map(|chosen| does.swap_remove(chosen)) {
        Some(Does::Open(overlay)) => app.overlay = Some(*overlay),
        Some(Does::Remove) => app.remove_talk(with.clone(), false),
        Some(Does::Run(what)) => {
            if let Recipient::Agent(who) = with {
                what.carry_out(app, who.clone());
            }
        }
        None => {}
    }
}
