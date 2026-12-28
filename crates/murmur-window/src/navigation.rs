//! The way to every view, and the state of the connection.

use eframe::egui::{self, Align, CornerRadius, Id, Layout, Sense, Ui, Vec2};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Row, icon_button, row},
    model::Connection,
    overlays::{Overlay, finder::Finder},
    theme::{self, Palette, Tone},
    views,
};

/// Shows only icons if it is narrow.
pub fn show(app: &mut App, ui: &mut Ui, narrow: bool) {
    if !narrow {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                views::places::title(app, ui);
                connection(app, ui);
            });
        });
        ui.add_space(10.0);
    } else {
        views::places::small(app, ui);
    }
    ui.spacing_mut().item_spacing.y = 2.0;
    for (index, view) in View::ALL.into_iter().enumerate() {
        let count = waiting(app, view);
        let label = if count > 0 {
            format!("{}, {count} waiting", view.name())
        } else {
            view.name().to_owned()
        };
        let line = Row {
            id: Id::unique(("view", index)),
            height: 36.0,
            selected: app.view == view,
            bleed: 0.0,
            name: &label,
        };
        let response = row(ui, &line, |ui| {
            let selected = app.view == view;
            let tone = if selected { Tone::Accent } else { Tone::Plain };
            kit::icon(ui, view.icon(), 18.0, tone);
            if narrow {
                return;
            }
            let color = if selected { None } else { Some(Tone::Plain) };
            kit::text(ui, view.name(), theme::medium(theme::BODY), color);
            if count > 0 {
                kit::right(ui, |ui| counter(ui, count, view == View::Approvals));
            }
        });
        if narrow {
            bubble(ui, &response, count);
        }
        let tip = format!("{label} (Ctrl+{})", index + 1);
        if response.on_hover_text(tip).clicked() {
            app.view = view;
        }
    }
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if narrow {
            if icon_button(ui, icons::KEYBOARD, "Keyboard shortcuts (F1)").clicked() {
                app.overlay = Some(Overlay::Help);
            }
            if icon_button(ui, icons::MAGNIFYING_GLASS, "Go to (Ctrl+K)").clicked() {
                app.overlay = Some(Overlay::Finder(Finder::go_to()));
            }
            return;
        }
        let help = Button::new("Shortcuts")
            .icon(icons::KEYBOARD)
            .bare()
            .tip("F1");
        if ui.add(help).clicked() {
            app.overlay = Some(Overlay::Help);
        }
        let find = Button::new("Go to")
            .icon(icons::MAGNIFYING_GLASS)
            .bare()
            .tip("Ctrl+K");
        if ui.add(find).clicked() {
            app.overlay = Some(Overlay::Finder(Finder::go_to()));
        }
    });
}

fn waiting(app: &App, view: View) -> usize {
    match view {
        View::Approvals => app
            .model
            .status
            .as_ref()
            .map_or(0, |s| s.approvals.len() + s.questions.len()),
        View::Transfers => app.model.active_transfers(),
        _ => 0,
    }
}

/// A number on the corner of an icon.
pub fn bubble(ui: &Ui, on: &egui::Response, count: usize) {
    if count == 0 {
        return;
    }
    let p = Palette::of(ui);
    let center = on.rect.right_top() + Vec2::new(-9.0, 9.0);
    ui.painter().circle_filled(center, 8.0, p.warn);
    ui.painter().text(
        center,
        egui::Align2::CENTER_CENTER,
        count.min(99),
        theme::bold(10.0),
        p.side,
    );
}

fn counter(ui: &mut Ui, count: usize, urgent: bool) {
    let p = Palette::of(ui);
    let (fill, color) = if urgent {
        (p.warn, p.side)
    } else {
        (p.raised, p.soft)
    };
    let galley = ui
        .painter()
        .layout_no_wrap(count.to_string(), theme::bold(11.5), color);
    let size = Vec2::new((galley.size().x + 12.0).max(20.0), 20.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter()
        .galley(rect.center() - galley.size() / 2.0, galley, color);
}

fn connection(app: &App, ui: &mut Ui) {
    let (glyph, word, tone) = match &app.model.connection {
        Connection::Online => (icons::CHECK_CIRCLE, "Connected", Tone::Good),
        Connection::Connecting => (icons::HOURGLASS, "Connecting", Tone::Plain),
        Connection::Offline(_) => (icons::PLUGS, "Disconnected", Tone::Bad),
    };
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        kit::icon(ui, glyph, theme::ICON_SMALL, tone);
        kit::text(ui, word, theme::regular(theme::SMALL), Some(tone));
    });
}
