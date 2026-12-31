//! The parts around every view: navigation, errors, status line and shortcuts.

mod notices;

use std::time::Duration;

use eframe::egui::{self, CentralPanel, CornerRadius, Frame, Id, Margin, Panel, Ui};

pub use self::notices::problems;
use crate::{
    app::App,
    icons,
    kit::{self, Button, Undone},
    model::is_over,
    navigation, text,
    theme::{self, Palette, Tone},
    views,
    whose::Place,
};

/// How long a small window shows a result, in milliseconds.
pub const SHOWN_DONE: u64 = 4_000;

/// The navigation is at the side, and at the bottom of a window that is as small
/// as a phone. There it leaves when one conversation or agent fills the view.
pub fn show(app: &mut App, ui: &mut Ui) {
    undo(app, ui.ctx());
    sent(app, ui.ctx());
    if app.herdr.is_open {
        return crate::herdr::show(app, ui);
    }
    let p = Palette::of(ui);
    let (small, narrow) = (theme::is_small(ui), theme::is_narrow(ui.ctx()));
    let side = match narrow {
        _ if small => 0.0,
        true => 60.0,
        false => 208.0,
    };
    let width = ui.available_width() - side;
    let beside = kit::space_beside(ui, width);
    app.width = width - 2.0 * beside;
    let alone = small && app.is_alone();
    if small {
        if !alone {
            navigation::at_bottom(app, ui);
        }
    } else {
        at_side(app, ui, side, narrow);
    }
    CentralPanel::default()
        .frame(Frame::new().fill(p.page))
        .show(ui, |ui| {
            let mut place = ui.max_rect().shrink2(egui::vec2(beside, 0.0));
            place.min.y += if small { 8.0 } else { 16.0 };
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(place));
            if narrow && !small {
                views::places::line(app, ui);
            }
            let start = ui.cursor().top();
            notices::problems(app, ui);
            views::waiting::bar(app, ui);
            if ui.cursor().top() > start {
                ui.add_space(theme::GAP);
            }
            views::show(app, ui);
        });
    if small {
        result(app, ui.ctx());
    }
}

/// What was just done and can be taken back, above every view.
fn undo(app: &mut App, ctx: &egui::Context) {
    let Some((undo, with)) = &mut app.managing.undo else {
        return;
    };
    let Some(undone) = undo.show(ctx) else {
        return;
    };
    let with = with.clone();
    app.managing.undo = None;
    if undone == Undone::Back {
        app.remove_talk(with, true);
    }
    // The button that had it is gone.
    let search = Id::unique(("field", "conversation filter"));
    ctx.memory_mut(|memory| memory.request_focus(search));
}

/// Where a message went for which murmur found the agent, with the way there.
fn sent(app: &mut App, ctx: &egui::Context) {
    // The other line has the same place.
    if app.managing.undo.is_some() {
        return;
    }
    let Some((said, spot)) = &mut app.router.sent else {
        return;
    };
    let Some(answer) = said.show(ctx) else {
        return;
    };
    let spot = spot.clone();
    // Another room opens only once nothing is on its way.
    if answer == Undone::Back && app.cannot_go(&spot.room).is_some() {
        return;
    }
    app.router.sent = None;
    if answer == Undone::Back {
        app.go_to(ctx, spot);
    }
}

fn at_side(app: &mut App, ui: &mut Ui, width: f32, narrow: bool) {
    let p = Palette::of(ui);
    Panel::bottom("status")
        .exact_size(theme::status(ui.ctx()))
        .show_separator_line(false)
        .frame(Frame::new().fill(p.side).inner_margin(Margin {
            left: 22,
            right: 16,
            ..Margin::ZERO
        }))
        .show(ui, |ui| {
            let edge = ui.max_rect() + egui::Margin::symmetric(22, 0);
            let line = egui::Stroke::new(1.0, p.line);
            ui.painter().hline(edge.x_range(), edge.top() + 0.5, line);
            status_line(app, ui);
        });
    Panel::left("navigation")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(width)
        .frame(Frame::new().fill(p.side).inner_margin(Margin {
            top: 16,
            bottom: 8,
            ..Margin::symmetric(10, 0)
        }))
        .show(ui, |ui| {
            let edge = ui.max_rect() + Margin::symmetric(10, 16);
            let line = egui::Stroke::new(1.0, p.line);
            ui.painter().vline(edge.right() - 0.5, edge.y_range(), line);
            kit::marks::within(ui, kit::marks::Place::Navigation, |ui| {
                navigation::show(app, ui, narrow);
            });
        });
}

/// A small window has no status line. It says for a moment what happened, over
/// whatever is below.
fn result(app: &App, ctx: &egui::Context) {
    let Some(done) = &app.notices.done else {
        return;
    };
    let left = SHOWN_DONE.saturating_sub(text::now().saturating_sub(done.at));
    if left == 0 {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(left + 20));
    egui::Area::new(Id::unique("result"))
        .order(egui::Order::Foreground)
        .fixed_pos(ctx.content_rect().min + egui::vec2(8.0, 8.0))
        .interactable(false)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            Frame::new()
                .fill(p.card)
                .stroke(egui::Stroke::new(1.0, p.good))
                .corner_radius(CornerRadius::same(theme::ROUND))
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::symmetric(14, 11))
                .show(ui, |ui| {
                    ui.set_width(ctx.content_rect().width() - 46.0);
                    ui.horizontal_top(|ui| {
                        kit::icon(ui, icons::CHECK, theme::ICON, Tone::Good);
                        let text = egui::RichText::new(&done.text);
                        let text = text.font(theme::medium(theme::BODY));
                        ui.add(egui::Label::new(text).wrap());
                    });
                });
        });
}

/// One quiet line with the last result and anything still going on.
fn status_line(app: &mut App, ui: &mut Ui) {
    ui.horizontal_centered(|ui| {
        ui.set_height(theme::status(ui.ctx()));
        if !app.pending.is_empty() {
            kit::icon(ui, icons::HOURGLASS, theme::ICON_SMALL, Tone::Plain);
            kit::faint(ui, "Working on it");
        } else if let Some(done) = &app.notices.done {
            kit::icon(ui, icons::CHECK, theme::ICON_SMALL, Tone::Good);
            let path = done.path.clone();
            let line = format!("{} · {}", done.text, text::when(done.at, text::now()));
            if let Some(path) = path {
                let copy = Button::new("Copy path").icon(icons::COPY).small().bare();
                if ui.add(copy).clicked() {
                    ui.ctx().copy_text(path.display().to_string());
                }
            }
            kit::text(ui, line, theme::regular(theme::SMALL), Some(Tone::Plain));
        } else {
            kit::faint(ui, "Ready");
        }
        kit::right(ui, |ui| {
            lock(app, ui, false);
            this_machine(app, ui, "This is ");
            if let Some(moving) = app.model.transfers.iter().find(|t| !is_over(t)) {
                let share = moving.done as f64 / moving.total.max(1) as f64 * 100.0;
                let name = views::transfers::title(moving);
                kit::faint(ui, format!("{name}: {share:.0}%"));
            }
        });
    });
}

/// Which machine the window belongs to. What is done here is done by it.
pub fn this_machine(app: &App, ui: &mut Ui, before: &str) {
    let status = app.model.status.as_ref();
    let own = status.and_then(|status| status.machines.iter().find(|m| m.is_this));
    if let Some(own) = own {
        let place = Place {
            agent: None,
            machine: format!("{before}{}", own.name),
            is_this: true,
        };
        let tip = "The machine that this window belongs to. It does what you do here";
        kit::place_mark(ui, &place).on_hover_text(tip);
    }
}

/// Whether the Human's own actions need the PIN, for rooms that have one.
pub fn lock(app: &mut App, ui: &mut Ui, icon_only: bool) {
    if !app
        .model
        .status
        .as_ref()
        .is_some_and(|status| status.pin_set)
    {
        return;
    }
    let (glyph, word, tip) = if app.model.is_locked() {
        (
            icons::LOCK,
            "Locked",
            "What you do yourself needs the PIN. Click to unlock (Ctrl+L)",
        )
    } else {
        (
            icons::LOCK_OPEN,
            "Unlocked",
            "Locks after 10 minutes without input. Click to lock (Ctrl+L)",
        )
    };
    let mut button = Button::new(word).icon(glyph).small().bare().tip(tip);
    if icon_only {
        button = button.icon_only();
    }
    if ui.add(button).clicked() {
        app.toggle_lock();
    }
}
