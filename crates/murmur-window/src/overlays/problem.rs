//! Everything about one problem: what, why, and what to do.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::Failure;

use super::Next;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    model::Connection,
    text,
    theme::Palette,
};

pub enum Problem {
    /// The connection, until it is there again.
    Offline,
    /// The newest of `Notices`.
    Shown,
}

impl Problem {
    pub fn show(&self, app: &mut App, ui: &mut Ui) -> Next {
        let is_offline = matches!(self, Self::Offline);
        let known = match (self, &app.model.connection) {
            (Self::Offline, Connection::Offline(failure)) => {
                Some(("Not connected".to_owned(), failure.clone(), false))
            }
            (Self::Offline, _) => None,
            (Self::Shown, _) => {
                let first = app.notices.problems.first();
                first.map(|one| (one.title.clone(), one.failure.clone(), one.says_message))
            }
        };
        let Some((title, failure, is_told)) = known else {
            return Next::Close;
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let tallest = (ui.available_height() - 120.0).max(80.0);
        let area = eframe::egui::ScrollArea::vertical().max_height(tallest);
        area.show(ui, |ui| {
            match is_told {
                // The title says what.
                true => {
                    lines(ui, &[("Why", &failure.why), ("Fix", &failure.fix)]);
                    kit::faint(ui, format!("Code: {}", failure.code));
                }
                false => facts(ui, &failure),
            }
            if !is_offline {
                super::explained(ui, &failure.code);
            }
            if is_offline {
                kit::note(
                    ui,
                    "This is the last known state. murmur connects again by itself, and text \
                     that is not sent is kept.",
                );
            }
        });
        let rest = app.notices.problems.len().saturating_sub(1);
        if !is_offline && rest > 0 {
            let more = text::plural(rest as u64, "more problem", "more problems");
            kit::note(ui, format!("{more} after this one."));
        }
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let word = if is_offline { "Try now" } else { "Dismiss" };
                if ui.add(Button::new(word).primary()).clicked() {
                    if is_offline {
                        app.link.retry();
                    } else {
                        app.notices.problems.remove(0);
                    }
                    if is_offline || rest == 0 {
                        next = Next::Close;
                    }
                }
                if ui.add(Button::new("Copy").icon(icons::COPY)).clicked() {
                    let whole = format!("{title}\n{}", text::clean(&failure.to_string()));
                    ui.ctx().copy_text(whole);
                }
            });
        });
        next
    }
}

/// What, why, and how to fix it.
pub fn facts(ui: &mut Ui, failure: &Failure) {
    let what = format!("{} [{}]", failure.message, failure.code);
    let all = [
        ("What", &what),
        ("Why", &failure.why),
        ("Fix", &failure.fix),
    ];
    lines(ui, &all);
}

fn lines(ui: &mut Ui, all: &[(&str, &String)]) {
    let color = Palette::of(ui).text;
    for (name, detail) in all.iter().filter(|(_, detail)| !detail.is_empty()) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::faint(ui, *name);
            let detail = RichText::new(text::clean(detail)).color(color);
            ui.add(Label::new(detail).wrap().selectable(true));
        });
    }
}
