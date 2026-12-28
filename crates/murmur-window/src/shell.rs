//! The parts around every view: navigation, errors, status line and shortcuts.

use std::time::Duration;

use eframe::egui::{
    self, Align, CentralPanel, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Panel,
    ScrollArea, Ui,
};

use crate::{
    app::{App, View, focus_if_free},
    icons,
    kit::{self, Button},
    model::{Connection, is_over},
    navigation,
    overlays::{Overlay, finder::Finder},
    text,
    theme::{self, Palette, Tone},
    views,
};

/// Below this width the navigation shows only icons.
const NARROW: f32 = 820.0;
/// How long a small window shows a result, in milliseconds.
pub const SHOWN_DONE: u64 = 4_000;

pub fn is_narrow(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() < NARROW
}

/// The navigation is at the side, and at the bottom of a window that is as small
/// as a phone. There it leaves when one conversation or agent fills the view.
pub fn show(app: &mut App, ui: &mut Ui) {
    if app.herdr.is_open {
        return crate::herdr::show(app, ui);
    }
    let p = Palette::of(ui);
    let (small, narrow) = (theme::is_small(ui), is_narrow(ui.ctx()));
    let side = if narrow { 56.0 } else { 196.0 };
    let margin = match small {
        true => Margin {
            left: 10,
            right: 8,
            top: 10,
            bottom: 8,
        },
        false => Margin {
            left: theme::PAD,
            right: 10,
            top: 14,
            bottom: 10,
        },
    };
    let around = margin.sum().x + if small { 0.0 } else { side };
    app.room = ui.available_width() - around;
    let alone = small && app.is_alone();
    if small {
        if !alone {
            navigation::at_bottom(app, ui);
        }
    } else {
        at_side(app, ui, side, narrow);
    }
    CentralPanel::default()
        .frame(Frame::new().fill(p.page).inner_margin(margin))
        .show(ui, |ui| {
            if small && !alone {
                views::places::top(app, ui);
            } else if narrow && !small {
                views::places::line(app, ui);
            }
            problems(app, ui);
            views::waiting::bar(app, ui);
            views::show(app, ui);
        });
    if small {
        result(app, ui.ctx());
    }
}

fn at_side(app: &mut App, ui: &mut Ui, width: f32, narrow: bool) {
    let p = Palette::of(ui);
    Panel::bottom("status")
        .exact_size(theme::status(ui.ctx()))
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(p.side)
                .inner_margin(Margin::symmetric(12, 0)),
        )
        .show(ui, |ui| status_line(app, ui));
    Panel::left("navigation")
        .resizable(false)
        .show_separator_line(false)
        .exact_size(width)
        .frame(
            Frame::new()
                .fill(p.side)
                .inner_margin(Margin::symmetric(8, 12)),
        )
        .show(ui, |ui| navigation::show(app, ui, narrow));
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
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(ctx.content_rect().width() - 42.0);
                    ui.horizontal_top(|ui| {
                        kit::icon(ui, icons::CHECK, theme::ICON_LIST, Tone::Good);
                        let text = egui::RichText::new(&done.text);
                        let text = text.font(theme::medium(theme::BODY));
                        ui.add(egui::Label::new(text).wrap());
                    });
                });
        });
}

/// Errors stay above the view, in full, until they are dismissed.
pub fn problems(app: &mut App, ui: &mut Ui) {
    if let Connection::Offline(failure) = &app.model.connection {
        let title = match app.model.status {
            Some(_) => "Disconnected. This is the last known state; unsent text is kept",
            None => "Not connected",
        };
        let failure = failure.clone();
        if problem(ui, title, &failure, "Reconnects by itself", Some("Try now")) {
            app.link.retry();
        }
        ui.add_space(theme::GAP);
    }
    let Some(first) = app.notices.problems.first().cloned() else {
        return;
    };
    let more = app.notices.problems.len() - 1;
    let extra = match more {
        0 => String::new(),
        _ => format!("{} more", text::plural(more as u64, "problem", "problems")),
    };
    if problem(ui, &first.title, &first.failure, &extra, Some("Dismiss")) {
        app.notices.problems.remove(0);
    }
    ui.add_space(theme::GAP);
}

fn problem(
    ui: &mut Ui,
    title: &str,
    failure: &murmur_proto::Failure,
    extra: &str,
    button: Option<&str>,
) -> bool {
    let p = Palette::of(ui);
    let mut pressed = false;
    Frame::new()
        .fill(p.wash(Tone::Bad))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::small_controls(ui, |ui| {
                kit::icon(ui, icons::WARNING_CIRCLE, theme::ICON_LIST, Tone::Bad);
                kit::right(ui, |ui| {
                    if let Some(name) = button {
                        pressed = ui.add(Button::new(name).small()).clicked();
                    }
                    let copy = Button::new("Copy").icon(icons::COPY).small().bare();
                    if ui.add(copy.tip("Copy the full error")).clicked() {
                        ui.ctx()
                            .copy_text(format!("{title}\n{}", clean(&failure.to_string())));
                    }
                    if !extra.is_empty() {
                        kit::faint(ui, extra);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::text(ui, title, theme::bold(theme::BODY), None);
                    });
                });
            });
            ScrollArea::vertical()
                .max_height(110.0)
                .min_scrolled_height(110.0)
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
                });
        });
    pressed
}

fn clean(value: &str) -> String {
    text::clean(value)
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
            if let Some(moving) = app.model.transfers.iter().find(|t| !is_over(t)) {
                let share = moving.done as f64 / moving.total.max(1) as f64 * 100.0;
                let name = views::transfers::title(moving);
                kit::faint(ui, format!("{name}: {share:.0}%"));
            }
        });
    });
}

/// Whether the Human's own actions need the PIN, for sessions that have one.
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
            "Your own actions need the PIN. Click to unlock (Ctrl+L)",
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

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    let pressed =
        |modifiers: Modifiers, key: Key| ctx.input_mut(|input| input.consume_key(modifiers, key));
    const VIEW_KEYS: [Key; 5] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5];
    if app.overlay.is_none() {
        for (key, view) in VIEW_KEYS.into_iter().zip(View::TABS) {
            if pressed(Modifiers::COMMAND, key) {
                app.go_to_tab(view);
                app.talk.focus = view == View::Messages;
            }
        }
        // The work of an agent belongs to the agents.
        let now = match app.view {
            View::Work => View::Agents,
            view => view,
        };
        let position = View::ALL.iter().position(|v| *v == now).unwrap_or(0);
        let count = View::ALL.len();
        let back = Modifiers::COMMAND | Modifiers::SHIFT;
        if pressed(back, Key::Tab) || pressed(Modifiers::COMMAND, Key::PageUp) {
            app.go(View::ALL[(position + count - 1) % count]);
        } else if pressed(Modifiers::COMMAND, Key::Tab)
            || pressed(Modifiers::COMMAND, Key::PageDown)
        {
            app.go(View::ALL[(position + 1) % count]);
        }
        if pressed(Modifiers::COMMAND, Key::K) {
            app.overlay = Some(Overlay::Finder(Finder::go_to()));
        }
        if pressed(Modifiers::COMMAND, Key::N) {
            app.overlay = Some(Overlay::Finder(Finder::write()));
        }
        if pressed(Modifiers::COMMAND, Key::L) {
            app.toggle_lock();
        }
        if pressed(Modifiers::COMMAND, Key::R) {
            app.link.retry();
        }
        if pressed(Modifiers::COMMAND, Key::D) {
            let problems = &mut app.notices.problems;
            problems.drain(..problems.len().min(1));
        }
        let asked = !app.typing && ctx.input(|i| i.key_pressed(Key::Questionmark));
        if asked || pressed(Modifiers::NONE, Key::F1) {
            app.overlay = Some(Overlay::Help);
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) && !ctx.any_popup_open() && !app.typing {
            app.close(ctx);
        }
        // Tab and the arrow keys need somewhere to start.
        if ctx.input(|i| i.key_pressed(Key::ArrowDown)) {
            let tab = app.view.tab();
            let index = View::TABS.iter().position(|v| *v == tab).unwrap_or(0);
            focus_if_free(ctx, Id::unique(("view", index)));
        }
    }
}
