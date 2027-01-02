//! That the room has no lead just now. murmur gives it one by itself, so the Human only
//! hears of it where murmur needs something from them.

use eframe::egui::Ui;
use murmur_proto::{Area, LeadAsk, Leading, MachineInfo, Request, StartLack, Status};

use super::{
    cards, joining,
    serving::{facts, own},
};
use crate::{
    action::Action,
    app::{App, View},
    icons,
    kit::{self, Button},
    overlays::{self, permit},
    people,
    place::Spot,
    theme::Palette,
};

const TITLE: &str = "This room has no lead";
const NEEDS: &str = "murmur gives a room its lead by itself, and needs you for that now. As soon \
                     as it is done, a lead starts. Your agents go on with what they have.";

/// The Human has to do something, so a card asks for it.
pub fn asks(status: &Status) -> Option<LeadAsk> {
    let is_away = matches!(status.roles.leading, Leading::Away { .. });
    status.roles.lead_asks.filter(|_| is_away)
}

pub fn card(app: &mut App, ui: &mut Ui, status: &Status) {
    if let Leading::Starting { machine } = &status.roles.leading {
        kit::block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let title = format!("A new lead is starting on {machine}");
            let accent = Palette::of(ui).accent;
            let about = "This takes up to 90 seconds";
            cards::title(ui, icons::HOURGLASS, accent, &title, about);
            kit::note(
                ui,
                "It first reads what the old one was working on, and then leads your agents. You \
                 need not do anything.",
            );
        });
        return;
    }
    let Some(ask) = asks(status) else { return };
    let (mut lacks, mut failed) = (None, None);
    if let Leading::Away {
        missing, failure, ..
    } = &status.roles.leading
    {
        (lacks, failed) = (missing.as_deref(), failure.as_ref());
    }
    ui.push_id("lead", |ui| {
        kit::block(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            let color = Palette::of(ui).warn;
            cards::title(ui, icons::CROWN, color, TITLE, "murmur can start none");
            if let Some(lacks) = lacks {
                kit::note(ui, lacks);
            }
            if let Some(failure) = failed {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    cards::strong(ui, "The last start did not work");
                    overlays::failure_lines(ui, failure);
                });
            }
            kit::note(ui, NEEDS);
            if let Some(closed) = app.model.guest() {
                kit::note(ui, format!("{closed}."));
                return;
            }
            way_out(app, ui, status, ask);
        });
    });
}

/// A machine where only the yes is missing, this one first.
fn without_yes(status: &Status) -> Option<&MachineInfo> {
    let is_closed = |one: &&MachineInfo| {
        StartLack::of(one).is_none() && !facts(one).is_some_and(|facts| facts.start_allowed)
    };
    let mut all: Vec<_> = own(status).filter(is_closed).collect();
    all.sort_by_key(|one| !one.is_this);
    all.first().copied()
}

/// One button, for what helps.
fn way_out(app: &mut App, ui: &mut Ui, status: &Status, ask: LeadAsk) {
    let blocked = app.model.blocked();
    if let Some(machine) = without_yes(status).filter(|_| ask == LeadAsk::AllowStart) {
        let word = format!("Allow starts on {}", machine.name);
        let button = Button::new(&word).icon(icons::CHECK).primary();
        let about = "murmur may then start a Claude there. It uses your Claude plan.";
        if cards::press(ui, button.blocked(blocked), about) {
            match machine.is_this {
                true => {
                    let action = Action::AllowStart(machine.name.clone(), true);
                    app.act(action, Request::AllowStart { allowed: true });
                }
                false => permit::open(app, &machine.name, Area::Starts),
            }
        }
        return;
    }
    let lack = own(status).find_map(|one| {
        let lack = StartLack::of(one).filter(|lack| lack.copy().is_some())?;
        Some((one, lack))
    });
    if let Some((machine, lack)) = lack {
        joining::lack_line(app, ui, machine, lack);
        return;
    }
    let machines = Button::new("Open Machines").icon(icons::DESKTOP).primary();
    let about = "There you see what each machine needs.";
    if cards::press(ui, machines, about) {
        app.go(View::Machines);
    }
}

/// The card of a room that is not shown. Its machines are not known here, so its button goes
/// there.
pub fn elsewhere(app: &mut App, ui: &mut Ui, room: &str) {
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        let color = Palette::of(ui).warn;
        let name = app.room_called(room);
        cards::title(ui, icons::CROWN, color, TITLE, "murmur can start none");
        kit::note(ui, NEEDS);
        let known = app.rooms().iter().find(|known| known.id == room);
        if let Some(owner) = known.and_then(people::owner) {
            let owner = format!("This room belongs to {owner}. Only {owner} can change that.");
            kit::note(ui, owner);
            return;
        }
        let open = Button::new("See what it needs")
            .icon(icons::CROWN)
            .primary()
            .blocked(app.cannot_go(room));
        let about = format!("Goes to {name}, which says what to do.");
        if cards::press(ui, open, &about) && cards::is_steady(app) {
            let spot = Spot {
                room: room.to_owned(),
                view: View::Home,
                who: None,
            };
            app.go_to(ui.ctx(), spot);
        }
    });
}
