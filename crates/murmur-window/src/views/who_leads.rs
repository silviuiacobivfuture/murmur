//! Who leads the room, why that changed, what the leads wrote down for the next one, and
//! whether murmur may start one here.

use eframe::egui::Ui;
use murmur_proto::{Leading, Status};

use super::{begin, lead};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::{self, new_agent::Leads},
    text, theme,
};

/// Said while the following is not shown.
pub fn in_short(status: &Status) -> String {
    let lead = status.lead.as_ref();
    lead.map_or("Nobody leads".into(), |lead| format!("{lead} leads"))
}

fn why(status: &Status) -> String {
    if let Leading::Away {
        missing: Some(missing),
        ..
    } = &status.roles.leading
    {
        return missing.clone();
    }
    if let Leading::Away { removed: true, .. } | Leading::Waiting { removed: true, .. } =
        &status.roles.leading
    {
        return "You removed the last lead. Nobody gives out work here now.".into();
    }
    match (&status.roles.lead_change, &status.lead) {
        (Some(change), _) => change.words.clone(),
        (None, Some(_)) => "You chose it, or it was the first agent here.".into(),
        (None, None) => "The first agent of this room becomes the lead.".into(),
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    // What to do comes first, also right after a yes for starts further below.
    lead::card(app, ui, status);
    if status.lead.is_none() && status.roles.leading == Leading::None && app.model.guest().is_none()
    {
        kit::block(ui, |ui| {
            let start = Button::new("Start a new lead").icon(icons::ROBOT).primary();
            if ui.add(start.blocked(app.model.blocked())).clicked() {
                app.new_lead(Leads::default());
            }
        });
    }
    kit::block(ui, |ui| {
        kit::text(ui, in_short(status), theme::bold(theme::BODY), None);
        kit::note(ui, why(status));
        kit::note(
            ui,
            "If the lead is gone for 3 minutes, another one takes over by itself, on any of your \
             machines. When the old one comes back, it does not lead any more. To choose the \
             lead yourself, open Overview.",
        );
    });
    kit::block(ui, |ui| notes(app, ui));
    kit::block(ui, |ui| begin::settings(app, ui, status));
}

fn notes(app: &mut App, ui: &mut Ui) {
    let title = "Notes for the next lead";
    kit::text(ui, title, theme::medium(theme::BODY), None);
    let word = match &app.board.lead_notes {
        Some(Ok(_)) => "Read them again",
        _ => "Show the notes",
    };
    let button = Button::new(word).icon(icons::FILE);
    if ui.add(button.blocked(app.model.blocked())).clicked() {
        app.tend_board();
        app.read_lead_notes();
    }
    match &app.board.lead_notes {
        None => {
            let about = "The lead writes down here what the next one needs. They stay in the \
                         room if the lead is gone.";
            kit::note(ui, about);
        }
        Some(Err(failure)) => overlays::failure_lines(ui, failure),
        Some(Ok(all)) if all.is_empty() => {
            kit::note(ui, "No lead wrote notes yet.");
        }
        Some(Ok(all)) => {
            for one in all {
                let when = text::when(one.at, text::now());
                kit::note(ui, format!("{} · {when}", one.by));
                kit::text(ui, one.text.as_str(), theme::regular(theme::BODY), None);
            }
        }
    }
}
