//! Files, clips and messages moving between machines.

use eframe::egui::{Align, Layout, Ui, Vec2};
use murmur_proto::{Direction, Moving, Request, Transfer, TransferAsk};

use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    model::is_over,
    text,
    theme::{self, Tone},
    views::plane::sentence,
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let about = match app.model.active_transfers() {
        0 => "Nothing is moving now".to_owned(),
        count => format!("{count} in progress"),
    };
    super::header(app, ui, "Transfers", &about, |_, _| {});
    super::parts(app, ui);
    if app.model.transfers.is_empty() {
        kit::empty(
            ui,
            icons::ARROWS_DOWN_UP,
            "No transfers yet",
            "Files on their way to or from another machine appear here with their progress. To \
             send a file, drop it anywhere on this window.",
        );
        return;
    }
    let shown = &*app;
    let mut wish = None;
    let (over, active): (Vec<_>, Vec<_>) = shown.model.transfers.iter().partition(|t| is_over(t));
    kit::column(ui, "transfers", theme::WIDEST, |ui| {
        for (part, group) in [("In progress", active), ("Finished", over)] {
            if group.is_empty() {
                continue;
            }
            kit::heading(ui, part);
            kit::block(ui, |ui| {
                for transfer in group {
                    if let Some(again) = line(shown, ui, transfer) {
                        wish = Some((transfer.id, title(transfer), again));
                    }
                }
            });
            ui.add_space(8.0);
        }
    });
    if let Some((id, name, again)) = wish {
        let ask = match again {
            true => TransferAsk::Again { id },
            false => TransferAsk::Cancel { id },
        };
        app.act(Action::Transfer { name, again }, Request::Transfers(ask));
    }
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

/// A file that is fetched again is a new line, the newest first.
fn is_fetched_again(app: &App, transfer: &Transfer) -> bool {
    let newer = app.model.transfers.iter();
    let mut newer = newer.take_while(|one| one.id != transfer.id);
    newer.any(|one| {
        one.what == Moving::File
            && (&one.name, &one.machine) == (&transfer.name, &transfer.machine)
            && one.direction == transfer.direction
    })
}

const KEPT: &str = "What arrived is kept. \"Try again\" goes on from there.";

fn why_stopped(transfer: &Transfer, may_retry: bool) -> &'static str {
    match (transfer.cancelled, transfer.direction, may_retry) {
        (true, _, true) => "You stopped it. The parts that arrived are kept.",
        (true, ..) => "You stopped it.",
        (_, Direction::Sending, _) => {
            "It stopped before it was complete. The other machine fetches the rest when it is \
             connected again."
        }
        (.., true) => {
            "It stopped before it was complete. Check that the other machine is online. Then try \
             again. murmur skips the parts that arrived."
        }
        _ => "It stopped before it was complete. Check that the other machine is online.",
    }
}

/// Returns whether the Human wants the file again, or wants it to stop.
fn line(app: &App, ui: &mut Ui, transfer: &Transfer) -> Option<bool> {
    let mut wish = None;
    let is_file = transfer.what == Moving::File;
    let may_retry = transfer.failed
        && is_file
        && transfer.direction == Direction::Receiving
        && !is_fetched_again(app, transfer);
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
            if is_file && !is_over(transfer) {
                let name = format!("Stop {}", text::one_line(&transfer.name, 60));
                let stop = kit::icon_button_if(ui, icons::X, &name, app.model.blocked());
                if stop.clicked() {
                    wish = Some(false);
                }
            }
            if transfer.cancelled {
                kit::badge(ui, icons::X_CIRCLE, "Stopped", Tone::Plain);
            } else if transfer.failed {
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
        match &transfer.why {
            Some(why) => {
                let percent = (share * 100.0).floor();
                let title = format!("Stopped at {percent:.0}%: {}", why.message);
                kit::text(ui, title, theme::medium(theme::BODY), None);
                let (reason, fix) = (sentence(&why.why), sentence(&why.fix));
                kit::note(ui, format!("{reason} {fix}"));
                if may_retry && transfer.done > 0 {
                    kit::note(ui, KEPT);
                }
            }
            // An older murmur does not say it.
            None => _ = kit::note(ui, why_stopped(transfer, may_retry)),
        }
        if may_retry {
            let name = format!("Try again: {}", title(transfer));
            let again = Button::new("Try again").named(&name);
            let again = again.icon(icons::ARROWS_CLOCKWISE).small();
            if ui.add(again.blocked(app.model.blocked())).clicked() {
                wish = Some(true);
            }
        }
    } else if !finished {
        kit::progress(ui, share as f32, Tone::Accent);
    }
    wish
}
