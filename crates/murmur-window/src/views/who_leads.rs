//! Who leads the room, why that changed, what the leads wrote down for the next one, and
//! whether murmur may start one here.

use eframe::egui::Ui;
use murmur_proto::{Leading, Status};

use super::{begin, lead};
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays, text, theme,
};

/// Said while the following is not shown.
pub fn in_short(status: &Status) -> String {
    let lead = status.lead.as_ref();
    lead.map_or("Nobody leads".into(), |lead| format!("{lead} leads"))
}

/// Why this one, and where it is. One line for each.
fn why(status: &Status) -> Vec<String> {
    let roles = &status.roles;
    if let Leading::Away { missing, .. } = &roles.leading {
        let words = missing.clone();
        return vec![words.unwrap_or_else(|| "murmur looks for another lead.".into())];
    }
    let change = roles.lead_change.as_ref().map(|one| one.words.clone());
    let all: Vec<_> = change.into_iter().chain(roles.lead_place.clone()).collect();
    match (all.is_empty(), &status.lead) {
        (false, _) => all,
        (true, Some(_)) => vec!["It leads since murmur chose it as the first one.".into()],
        (true, None) => vec!["murmur chooses a lead by itself.".into()],
    }
}

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    // What to do comes first, also right after a yes for starts further below.
    lead::card(app, ui, status);
    kit::block(ui, |ui| {
        kit::text(ui, in_short(status), theme::bold(theme::BODY), None);
        for line in why(status) {
            kit::note(ui, line);
        }
        kit::note(
            ui,
            "A room always has one lead. murmur chooses it and its machine by itself, by how \
             reliable your machines are. If the lead is gone for 3 minutes, another one takes \
             over.",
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
