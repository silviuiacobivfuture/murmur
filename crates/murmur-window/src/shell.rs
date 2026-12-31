//! The parts around every view: navigation, the line for what waits, and what was
//! just done.

use std::time::Duration;

use eframe::egui::{self, CentralPanel, CornerRadius, Frame, Id, Margin, Panel, Ui};

use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, Undone},
    manage::Taken,
    moving,
    navigation::{self, SIDE},
    text,
    theme::{self, Palette, Tone},
    top, views,
    whose::Place,
};

/// How long a result is shown, in milliseconds.
pub const SHOWN_DONE: u64 = 4_000;

/// The navigation is at the side, and at the bottom of a narrow window. There it
/// leaves when one conversation, agent or room fills the view.
pub fn show(app: &mut App, ui: &mut Ui) {
    moving::begin(ui.ctx());
    undo(app, ui.ctx());
    undo_text(app, ui.ctx());
    sent(app, ui.ctx());
    if app.herdr.is_open {
        return crate::herdr::show(app, ui);
    }
    let p = Palette::of(ui);
    let narrow = theme::is_narrow(ui.ctx());
    let side = if narrow { 0.0 } else { SIDE };
    let width = ui.available_width() - side;
    let beside = kit::space_beside(ui, width);
    app.width = width - 2.0 * beside;
    if !narrow {
        at_side(app, ui);
    } else if !(app.is_alone() || app.managing.is_open()) {
        navigation::at_bottom(app, ui);
    }
    CentralPanel::default()
        .frame(Frame::new().fill(p.page))
        .show(ui, |ui| {
            let mut place = ui.max_rect().shrink2(egui::vec2(beside, 0.0));
            place.min.y += if narrow { 8.0 } else { 24.0 };
            let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(place));
            top::show(app, ui);
            views::show(app, ui);
        });
    result(app, ui.ctx());
}

/// What was just done and can be taken back, above every view.
fn undo(app: &mut App, ctx: &egui::Context) {
    let Some((undo, _)) = &mut app.managing.undo else {
        return;
    };
    let Some(undone) = undo.show(ctx) else {
        return;
    };
    let is_back = undone == Undone::Back;
    match app.managing.undo.take() {
        Some((_, Taken::Talk(with))) if is_back => app.remove_talk(with, true),
        Some((_, Taken::Agent(back))) => {
            if is_back {
                app.move_back(back);
            }
            return;
        }
        _ => {}
    }
    // The button that had it is gone.
    let search = Id::unique(("field", "conversation filter"));
    ctx.memory_mut(|memory| memory.request_focus(search));
}

/// The same for what stood in the editor of a text.
fn undo_text(app: &mut App, ctx: &egui::Context) {
    let Some((undo, _)) = app.texts.undo.as_mut().filter(|_| app.view == View::Text) else {
        return;
    };
    if let Some(undone) = undo.show(ctx)
        && let Some((_, before)) = app.texts.undo.take()
        && undone == Undone::Back
    {
        app.undo_draft(before);
    }
}

/// Where a message went for which murmur found the agent, with the way there.
fn sent(app: &mut App, ctx: &egui::Context) {
    // The other line has the same place.
    let is_text = app.view == View::Text && app.texts.undo.is_some();
    if is_text || app.managing.undo.is_some() {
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

fn at_side(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    Panel::left("navigation")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(SIDE)
        .frame(Frame::new().fill(p.side).inner_margin(Margin {
            top: 16,
            bottom: 12,
            ..Margin::symmetric(12, 0)
        }))
        .show(ui, |ui| {
            kit::marks::within(ui, kit::marks::Place::Navigation, |ui| {
                navigation::at_side(app, ui);
            });
        });
}

/// Says for a moment what happened, over whatever is below. A saved file stays a
/// little longer, to copy its path.
fn result(app: &mut App, ctx: &egui::Context) {
    let Some(done) = &app.notices.done else {
        return;
    };
    // The line that takes something back has the same place.
    if app.view == View::Text && app.texts.undo.is_some() {
        return;
    }
    let shown = match done.path {
        Some(_) => 2 * SHOWN_DONE,
        None => SHOWN_DONE,
    };
    let left = shown.saturating_sub(text::now().saturating_sub(done.at));
    if left == 0 {
        return;
    }
    ctx.request_repaint_after(Duration::from_millis(left + 20));
    let screen = ctx.content_rect();
    // Above a sheet, which leaves room for it, and above the field of a conversation.
    let has_sheet = ctx.memory(|memory| memory.top_modal_layer().is_some());
    let name = Id::unique("result");
    let new = || egui::Area::new(name).order(egui::Order::Foreground);
    let below = |by: f32| new().anchor(egui::Align2::CENTER_BOTTOM, [0.0, -by]);
    let area = match (has_sheet, theme::is_narrow(ctx)) {
        (true, _) => new().anchor(egui::Align2::CENTER_TOP, [0.0, 8.0]),
        (false, true) => kit::above_foot(ctx, new(), name).unwrap_or_else(|| below(74.0)),
        (false, false) => kit::above_foot(ctx, new(), name).unwrap_or_else(|| below(24.0)),
    };
    area.interactable(done.path.is_some()).show(ctx, |ui| {
        Frame::new()
            .fill(Palette::of(ui).raised)
            .corner_radius(CornerRadius::same(theme::ROUND))
            .shadow(ui.visuals().popup_shadow)
            .inner_margin(Margin::symmetric(16, 11))
            .show(ui, |ui| {
                let copy = if done.path.is_some() { 110.0 } else { 0.0 };
                let widest = 528.0_f32.min(screen.width() - 64.0) - copy;
                ui.horizontal(|ui| {
                    kit::icon(ui, icons::CHECK, theme::ICON_LIST, Tone::Good);
                    ui.scope(|ui| {
                        ui.set_max_width(widest - 28.0);
                        let words = egui::RichText::new(&done.text);
                        let words = words.font(theme::medium(theme::BODY));
                        let words = egui::Label::new(words);
                        ui.add(match has_sheet {
                            true => words.truncate(),
                            false => words.wrap(),
                        });
                    });
                    if let Some(path) = &done.path {
                        let copy = Button::new("Copy path").icon(icons::COPY).small();
                        if ui.add(copy).clicked() {
                            ui.ctx().copy_text(path.display().to_string());
                        }
                    }
                });
            });
    });
}

/// Which machine the window belongs to. What is done here is done by it.
pub fn this_machine(app: &App, ui: &mut Ui) {
    let status = app.model.status.as_ref();
    let own = status.and_then(|status| status.machines.iter().find(|m| m.is_this));
    if let Some(own) = own {
        let place = Place {
            agent: None,
            machine: format!("This is {}", own.name),
            is_this: true,
        };
        let tip = "The machine that this window belongs to. It does what you do here";
        kit::place_mark(ui, &place).on_hover_text(tip);
    }
}

/// Whether the Human's own actions need the PIN, for rooms that have one.
pub fn lock(app: &mut App, ui: &mut Ui, icon_only: bool) {
    let status = app.model.status.as_ref();
    if !status.is_some_and(|status| status.pin_set) {
        return;
    }
    let (glyph, word, tip) = match app.model.is_locked() {
        true => (
            icons::LOCK,
            "Locked",
            "What you do yourself needs the PIN. Press to unlock",
        ),
        false => (
            icons::LOCK_OPEN,
            "Unlocked",
            "Locks after 10 minutes without input. Press to lock",
        ),
    };
    let button = Button::new(word).icon(glyph).tip(tip);
    let button = match icon_only {
        true => button.icon_only(),
        false => button.key("L"),
    };
    if ui.add(button).clicked() {
        app.toggle_lock();
    }
}
