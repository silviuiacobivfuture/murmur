//! Why the steps of an agent do not stand between its messages, said where they would be.

use eframe::egui::Ui;
use murmur_core::{Address, Recipient};

use super::items::Asked;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    people,
    theme::Tone,
    views::work,
};

/// Why nobody can read them here, whatever was read before.
pub fn closed(app: &App, who: &Address) -> Option<(&'static str, String)> {
    let Some(machine) = app.machine_of(who) else {
        let words = "This agent is closed. What it did can be read again once it is back.";
        return Some((icons::ROBOT, words.into()));
    };
    if let Some(human) = people::other(machine) {
        let words = format!("Only {human} can see what this agent does.");
        return Some((icons::LOCK, words));
    }
    let words = "What this agent does needs your PIN. It can hold secrets.";
    app.model.is_locked().then(|| (icons::LOCK, words.into()))
}

/// One quiet line below the last message. Nothing if the steps are there.
pub fn reason(app: &App, ui: &mut Ui, with: &Recipient, asked: &mut Asked) {
    let Recipient::Agent(who) = with else { return };
    let is_foreign = app
        .machine_of(who)
        .is_some_and(|machine| machine.is_foreign);
    let (glyph, words) = match closed(app, who) {
        Some(why) => why,
        None => {
            let track = app.work.track(&None);
            let track = track.filter(|_| app.work.who.as_ref() == Some(who));
            let Some(track) = track else { return };
            let Some(stuck) = &track.stuck else {
                if !track.is_loaded && app.model.is_online() {
                    kit::faint(ui, "Loading what it did");
                }
                return;
            };
            let Some(machine) = app.machine_of(who) else {
                return;
            };
            let name = app.model.title(who);
            let (glyph, title, help) = work::not_read(&stuck.failure, &name, &machine.name);
            (glyph, format!("{title}. {help}"))
        }
    };
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        kit::icon(ui, glyph, crate::theme::ICON_SMALL, Tone::Plain);
        ui.vertical(|ui| {
            kit::details(ui, words);
            // The view of the work has the button for what helps.
            let can_help = !is_foreign && app.machine_of(who).is_some();
            if can_help && ui.add(Button::new("See what helps").small()).clicked() {
                asked.see = true;
            }
        });
    });
}
