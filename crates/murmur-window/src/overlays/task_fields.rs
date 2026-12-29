//! The fields of the sheet of a task.

use eframe::egui::{Id, Label, Response, RichText, Ui};

use crate::{
    kit::{self, Select},
    theme::{self, Palette},
};

/// A choice that is only shown if there is one.
pub fn pick(
    ui: &mut Ui,
    label: &str,
    options: &[(String, String)],
    now: Option<usize>,
) -> Option<usize> {
    if options.len() < 2 {
        return None;
    }
    let word = now.map_or("Choose", |now| &options[now].0);
    kit::controls(ui, |ui| {
        kit::text(ui, label, theme::medium(theme::SMALL), None);
        Select {
            id: label,
            name: &format!("{label}: {word}"),
            word,
            width: 176.0,
            blocked: None,
        }
        .show(ui, options, now)
    })
}

/// A field of several lines with its name above and what becomes of it below.
pub fn long(
    ui: &mut Ui,
    label: &str,
    typed: &mut String,
    help: Option<&str>,
    is_optional: bool,
) -> Response {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        kit::line(ui, 16.0, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            kit::text(ui, label, theme::medium(theme::SMALL), None);
            if is_optional {
                kit::faint(ui, "Optional");
            }
        });
        let id = Id::unique(("task field", label));
        let field = kit::lines_field(ui, id, label, typed, 3);
        if let Some(help) = help {
            let color = Palette::of(ui).soft;
            let help = RichText::new(help).font(theme::regular(theme::SMALL));
            ui.add(Label::new(help.color(color)).wrap());
        }
        field
    })
    .inner
}
