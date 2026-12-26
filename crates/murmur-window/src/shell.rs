//! The parts around every view: navigation, errors, status line and shortcuts.

use eframe::egui::{
    self, Align, CentralPanel, CornerRadius, Frame, Id, Key, Layout, Margin, Modifiers, Panel,
    ScrollArea, Ui, Vec2,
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

pub fn show(app: &mut App, ui: &mut Ui) {
    let p = Palette::of(ui);
    let narrow = ui.available_width() < NARROW;
    Panel::bottom("status")
        .exact_size(30.0)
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
        .exact_size(if narrow { 56.0 } else { 196.0 })
        .frame(
            Frame::new()
                .fill(p.side)
                .inner_margin(Margin::symmetric(8, 12)),
        )
        .show(ui, |ui| navigation::show(app, ui, narrow));
    CentralPanel::default()
        .frame(Frame::new().fill(p.page).inner_margin(Margin {
            left: theme::PAD,
            right: 10,
            top: 14,
            bottom: 10,
        }))
        .show(ui, |ui| {
            if narrow {
                views::places::line(app, ui);
            }
            problems(app, ui);
            views::waiting::bar(app, ui);
            views::show(app, ui);
        });
}

/// Errors stay above the view, in full, until they are dismissed.
fn problems(app: &mut App, ui: &mut Ui) {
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
            kit::line(ui, 28.0, |ui| {
                kit::icon(ui, icons::WARNING_CIRCLE, 18.0, Tone::Bad);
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
                        ui.horizontal_top(|ui| {
                            ui.allocate_ui(Vec2::new(32.0, 16.0), |ui| {
                                ui.set_width(32.0);
                                kit::faint(ui, name);
                            });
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
        ui.set_height(30.0);
        if !app.pending.is_empty() {
            kit::icon(ui, icons::HOURGLASS, 14.0, Tone::Plain);
            kit::faint(ui, "Working on it");
        } else if let Some(done) = &app.notices.done {
            kit::icon(ui, icons::CHECK, 14.0, Tone::Good);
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
            lock(app, ui);
            if let Some(moving) = app.model.transfers.iter().find(|t| !is_over(t)) {
                let share = moving.done as f64 / moving.total.max(1) as f64 * 100.0;
                let name = views::transfers::title(moving);
                kit::faint(ui, format!("{name}: {share:.0}%"));
            }
        });
    });
}

/// Whether the Human's own actions need the PIN, for sessions that have one.
fn lock(app: &mut App, ui: &mut Ui) {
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
    if ui
        .add(Button::new(word).icon(glyph).small().bare().tip(tip))
        .clicked()
    {
        app.toggle_lock();
    }
}

pub fn shortcuts(app: &mut App, ctx: &egui::Context) {
    let pressed =
        |modifiers: Modifiers, key: Key| ctx.input_mut(|input| input.consume_key(modifiers, key));
    const VIEW_KEYS: [Key; 7] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
    ];
    if app.overlay.is_none() {
        for (key, view) in VIEW_KEYS.into_iter().zip(View::ALL) {
            if pressed(Modifiers::COMMAND, key) {
                app.view = view;
                app.talk.focus = view == View::Conversations;
            }
        }
        let position = View::ALL.iter().position(|v| *v == app.view).unwrap_or(0);
        let count = View::ALL.len();
        let back = Modifiers::COMMAND | Modifiers::SHIFT;
        if pressed(back, Key::Tab) || pressed(Modifiers::COMMAND, Key::PageUp) {
            app.view = View::ALL[(position + count - 1) % count];
        } else if pressed(Modifiers::COMMAND, Key::Tab)
            || pressed(Modifiers::COMMAND, Key::PageDown)
        {
            app.view = View::ALL[(position + 1) % count];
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
            let index = View::ALL.iter().position(|v| *v == app.view).unwrap_or(0);
            focus_if_free(ctx, Id::unique(("view", index)));
        }
    }
}
