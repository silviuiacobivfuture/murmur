//! Files, clips and messages moving between machines.

use eframe::egui::{Align, Layout, Ui, Vec2};
use murmur_proto::{Direction, Moving, Transfer};

use crate::{
    app::App,
    icons, kit,
    model::is_over,
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let about = match app.model.active_transfers() {
        0 => "Nothing is moving now".to_owned(),
        count => format!("{count} in progress"),
    };
    super::header(app, ui, "Transfers", &about, |_, _| {});
    super::parts(app, ui, false);
    if app.model.transfers.is_empty() {
        kit::empty(
            ui,
            icons::ARROWS_DOWN_UP,
            "No transfers yet",
            "Files on their way to or from another machine appear here with their progress. \
             Drop a file anywhere on this window to send it.",
        );
        return;
    }
    let app = &*app;
    let (over, active): (Vec<_>, Vec<_>) = app.model.transfers.iter().partition(|t| is_over(t));
    kit::column(ui, "transfers", theme::WIDEST, |ui| {
        for (title, group) in [("In progress", active), ("Finished", over)] {
            if group.is_empty() {
                continue;
            }
            kit::heading(ui, title);
            kit::card(ui, |ui| {
                for (index, transfer) in group.into_iter().enumerate() {
                    if index > 0 {
                        kit::divider(ui);
                    }
                    line(app, ui, transfer);
                }
            });
            ui.add_space(8.0);
        }
    });
}

pub fn title(transfer: &Transfer) -> String {
    let kind = match transfer.what {
        Moving::Message => "Message",
        Moving::Clip => "Clipboard",
        Moving::File => "File",
    };
    match text::one_line(&transfer.name, 120) {
        name if name.is_empty() => kind.into(),
        name => name,
    }
}

fn line(app: &App, ui: &mut Ui, transfer: &Transfer) {
    let (arrow, preposition) = match transfer.direction {
        Direction::Sending => (icons::ARROW_UP, "to"),
        Direction::Receiving => (icons::ARROW_DOWN, "from"),
    };
    let share = transfer.done as f64 / transfer.total.max(1) as f64;
    let finished = is_over(transfer) && !transfer.failed;
    ui.horizontal(|ui| {
        kit::icon(ui, arrow, theme::ICON_LIST, Tone::Plain);
        if let Some(hash) = transfer.picture.filter(|_| finished) {
            app.loaded
                .picture(ui, &hash, &transfer.name, Vec2::splat(36.0));
        }
        kit::right(ui, |ui| {
            if transfer.failed {
                kit::badge(ui, icons::X_CIRCLE, "Failed", Tone::Bad);
            } else if finished {
                kit::badge(ui, icons::CHECK_CIRCLE, "Done", Tone::Good);
            } else {
                kit::text(
                    ui,
                    format!("{:.0}%", share * 100.0),
                    theme::medium(theme::BODY),
                    None,
                );
            }
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::text(ui, title(transfer), theme::medium(theme::BODY), None)
                    .on_hover_text(text::one_line(&transfer.name, 400));
                let amount = if finished {
                    text::size(transfer.total)
                } else {
                    format!(
                        "{} of {}",
                        text::size(transfer.done),
                        text::size(transfer.total)
                    )
                };
                let verb = match transfer.direction {
                    Direction::Sending if finished => "Sent",
                    Direction::Sending => "Sending",
                    Direction::Receiving if finished => "Received",
                    Direction::Receiving => "Receiving",
                };
                let verb = if transfer.failed {
                    "Stopped going"
                } else {
                    verb
                };
                kit::faint(
                    ui,
                    format!("{verb} {preposition} {} · {amount}", transfer.machine),
                );
            });
        });
    });
    if transfer.failed {
        kit::note(
            ui,
            "It stopped before it was complete. Check that the other machine is online, then \
             send it again; parts that arrived are not sent twice.",
        );
    } else if !finished {
        kit::progress(ui, share as f32, Tone::Accent);
    }
}
