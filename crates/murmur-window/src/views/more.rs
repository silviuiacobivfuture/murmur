//! The views that have no place at the bottom of a narrow window, and what else
//! belongs to the whole of it.

use eframe::egui::{Align, Id, Layout, Ui};

use super::{all_rooms, machines};
use crate::{
    app::{App, View},
    kit::{self, Row},
    navigation::Count,
    shell,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    super::header(app, ui, "More", "", |app, ui| shell::lock(app, ui, true));
    kit::column(ui, "more", theme::WIDEST, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for view in View::TABS {
            if view.below() == View::More && line(app, ui, view) {
                app.go(view);
            }
        }
    });
}

/// What is there now, in a few words.
fn about(app: &App, view: View) -> String {
    let count = Count::of(app, view);
    if count.number > 0 {
        return format!("{} {}", count.number, count.what);
    }
    match view {
        View::Rooms => all_rooms::in_short(app),
        View::Machines => machines::in_short(app),
        View::Log => "What murmur did, and who reaches whom".into(),
        View::Clipboard => "What you copied, and files on their way".into(),
        _ => "For this window and for the computer".into(),
    }
}

fn line(app: &App, ui: &mut Ui, view: View) -> bool {
    let about = about(app, view);
    let row = Row {
        id: Id::unique(("more", view.name())),
        height: 60.0,
        selected: false,
        bleed: kit::PADDING,
        name: &format!("{}, {about}", view.name()),
    };
    let opened = kit::row(ui, &row, |ui| {
        kit::icon(ui, view.icon(), theme::ICON_LIST, Tone::Plain);
        kit::right(ui, |ui| {
            kit::leads(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    kit::text(ui, view.name(), theme::medium(theme::BODY), None);
                    let small = theme::regular(theme::SMALL);
                    kit::text(ui, about, small, Some(Tone::Plain));
                });
            });
        });
    });
    opened.clicked()
}
