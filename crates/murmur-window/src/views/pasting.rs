//! The paste that is going on, or that was interrupted and can continue.

use eframe::egui::{Align, Layout, Ui};
use murmur_proto::{PasteInfo, PasteState, Request};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Tone},
};

/// Takes no room if there is none.
pub fn show(app: &mut App, ui: &mut Ui) {
    let status = app.model.status.as_ref();
    let Some(paste) = status.and_then(|status| status.paste.clone()) else {
        return;
    };
    kit::card(ui, |ui| card(app, ui, &paste));
    ui.add_space(8.0);
}

fn card(app: &mut App, ui: &mut Ui, paste: &PasteInfo) {
    let running = paste.state == PasteState::Running;
    kit::line(ui, theme::CONTROL, |ui| {
        kit::icon(ui, icons::CLIPBOARD_TEXT, 18.0, Tone::Accent);
        kit::right(ui, |ui| {
            if !running {
                buttons(app, ui, paste);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, title(paste), theme::medium(theme::BODY), None);
            });
        });
    });
    let (done, total) = (text::size(paste.done), text::size(paste.total));
    let names = text::one_line(&paste.names.join(", "), 160);
    kit::faint(ui, format!("{names} · {done} of {total} is here"));
    kit::progress(ui, f32::from(paste.percent()) / 100.0, Tone::Accent);
    if let Some(note) = note(paste) {
        kit::note(ui, note);
    }
}

fn buttons(app: &mut App, ui: &mut Ui, paste: &PasteInfo) {
    let offline = format!("{} is not online", paste.from);
    let waiting = (paste.state == PasteState::Waiting).then_some(offline.as_str());
    let resume = Button::new("Continue").small().primary();
    let resume = resume.blocked(app.model.blocked().or(waiting));
    if ui.add(resume).clicked() {
        app.act(Action::ContinuePaste, Request::ContinuePaste);
    }
    let forget = Button::new("Give up").small();
    if ui.add(forget.blocked(app.model.blocked())).clicked() {
        app.act(Action::ForgetPaste, Request::ForgetPaste);
    }
}

fn title(paste: &PasteInfo) -> String {
    match paste.state {
        PasteState::Running => format!("Pasting from {}", paste.from),
        _ => format!("The paste from {} was interrupted", paste.from),
    }
}

fn note(paste: &PasteInfo) -> Option<String> {
    let mut note = match paste.state {
        PasteState::Running => return None,
        PasteState::Ready => "Everything is still there. Continue fetches the rest and puts it on \
                              this machine's clipboard."
            .to_owned(),
        PasteState::Waiting => format!(
            "The rest is not here yet, and {} is not online. You can continue once it is back.",
            paste.from
        ),
    };
    if paste.is_old {
        note += " You copied something else since.";
    }
    Some(note)
}
