//! What is wrong, above every view.

use eframe::egui::{self, Align, Layout, ScrollArea, Ui};

use crate::{
    app::App,
    icons,
    kit::{self, Button},
    model::Connection,
    text,
    theme::{self, Palette, Tone},
};

/// Errors stay above the view, in full, until they are dismissed.
pub fn problems(app: &mut App, ui: &mut Ui) {
    if let Connection::Offline(failure) = &app.model.connection {
        let title = match app.model.status {
            Some(_) => "Disconnected. This is the last known state; unsent text is kept",
            None => "Not connected",
        };
        let failure = failure.clone();
        if problem(
            ui,
            title,
            &failure,
            "Reconnects by itself",
            Button::new("Try now"),
        ) {
            app.link.retry();
        }
    }
    let Some(first) = app.notices.problems.first().cloned() else {
        return;
    };
    let more = app.notices.problems.len() - 1;
    let extra = match more {
        0 => String::new(),
        _ => format!("{} more", text::plural(more as u64, "problem", "problems")),
    };
    if problem(
        ui,
        &first.title,
        &first.failure,
        &extra,
        Button::new("Dismiss").tip("Ctrl+D"),
    ) {
        app.notices.problems.remove(0);
    }
}

fn problem(
    ui: &mut Ui,
    title: &str,
    failure: &murmur_proto::Failure,
    extra: &str,
    button: Button<'_>,
) -> bool {
    let p = Palette::of(ui);
    let mut pressed = false;
    kit::notice(ui, p.bad, |ui| {
        kit::small_controls(ui, |ui| {
            kit::icon(ui, icons::WARNING_CIRCLE, theme::ICON_LIST, Tone::Bad);
            kit::right(ui, |ui| {
                pressed = ui.add(button.small()).clicked();
                let copy = Button::new("Copy").icon(icons::COPY).small().bare();
                if ui.add(copy.tip("Copy the full error")).clicked() {
                    ui.ctx()
                        .copy_text(format!("{title}\n{}", clean(&failure.to_string())));
                }
                if !extra.is_empty() && !theme::is_small(ui) {
                    kit::faint(ui, extra);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, title, theme::bold(theme::BODY), None);
                });
            });
        });
        let left = if theme::is_small(ui) { 0.0 } else { 26.0 };
        kit::indented(ui, left, |ui| {
            ScrollArea::vertical()
                .max_height(120.0)
                .min_scrolled_height(120.0)
                .id_salt(title)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let details = [
                        ("What", format!("{} [{}]", failure.message, failure.code)),
                        ("Why", failure.why.clone()),
                        ("Fix", failure.fix.clone()),
                    ];
                    for (name, detail) in details {
                        kit::labelled(ui, name, |ui| {
                            let detail = egui::RichText::new(clean(&detail)).color(p.text);
                            ui.add(egui::Label::new(detail).wrap().selectable(true));
                        });
                    }
                })
        });
    });
    pressed
}

fn clean(value: &str) -> String {
    text::clean(value)
}
