//! One line of an agent's work: something that was said, a tool and its result,
//! or what helps to see more. All texts are from a transcript, which anybody
//! could have written. They are only ever shown as text.

use eframe::egui::{
    Align, Color32, CornerRadius, Frame, Label, Layout, Margin, Rect, Response, RichText, Role,
    Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_core::Address;

use super::{
    message,
    work_lines::{At, Fold, Line, What},
    work_talks,
    work_text::entry,
};
use crate::{
    app::App,
    herdr::{entry as herdr_entry, look as look_of_herdr},
    icons,
    kit::{self, Button},
    look, text,
    theme::{self, Actor, Palette, Tone},
    work::track::{Id, Piece},
};

/// What the Human asked for on a line.
pub enum Wish {
    Toggle(String),
    /// More of a long text.
    More(Id, String),
    LookAgain(Id, String),
    Earlier(Id),
    EarlierTalks,
}

/// How far the bar and the contents of something open are from its left.
fn indent(ui: &Ui) -> (f32, f32) {
    match theme::is_small(ui) {
        _ if look_of_herdr::is_on(ui) => (4.0, 12.0),
        true => (8.0, 9.0),
        false => (20.0, 13.0),
    }
}

/// The width of all bars before a line that is this deep.
pub fn room(ui: &Ui, depth: usize) -> f32 {
    let (before, after) = indent(ui);
    // Something always fits beside them, however deep it goes.
    let most = (ui.available_width() - 160.0).max(0.0);
    ((before + after) * depth as f32).min(most)
}

/// The bar beside what belongs to a line above.
pub fn rail(ui: &Ui, line: Rect, depth: usize, more: f32, is_subagent: bool) {
    let p = Palette::of(ui);
    let (width, color) = match is_subagent {
        true => (2.0, p.actor(Actor::Subagent)),
        false => (1.0, p.line),
    };
    let left = line.left() + room(ui, depth) + indent(ui).0;
    let end = pos2(left + width, line.bottom() + more);
    let bar = Rect::from_min_max(pos2(left, line.top()), end);
    ui.painter().rect_filled(bar, 0.0, color);
}

pub fn draw(app: &App, ui: &mut Ui, who: &Address, line: &Line, wish: &mut Option<Wish>) {
    ui.set_width(ui.available_width());
    ui.spacing_mut().item_spacing.y = 6.0;
    if look_of_herdr::is_on(ui) && herdr_entry::draw(app, ui, line, wish) {
        return;
    }
    let p = Palette::of(ui);
    match &line.what {
        What::Fold(look) => {
            if fold(ui, look, line.rails.len()).clicked() {
                *wish = Some(Wish::Toggle(line.key.clone()));
            }
        }
        What::Said {
            actor,
            name,
            about,
            at,
        } => {
            let Some(piece) = piece(app, at) else { return };
            let is_inside = !line.rails.is_empty();
            said(ui, *actor, is_inside, |ui| {
                let time = piece.entry.at;
                title(ui, *actor, name, time, |ui| {
                    if !about.is_empty() {
                        kit::faint(ui, about);
                    }
                });
                entry(app, ui, at, piece, p.text, wish);
            });
        }
        What::Fault(at) => {
            let Some(piece) = piece(app, at) else { return };
            let margin = match look_of_herdr::is_on(ui) {
                true => Margin::symmetric(16, 2),
                false => Margin::symmetric(14, 10),
            };
            Frame::new()
                .fill(p.wash(Tone::Bad))
                .corner_radius(CornerRadius::same(theme::ROUND))
                .inner_margin(margin)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = 4.0;
                    kit::line(ui, 18.0, |ui| {
                        kit::icon(ui, icons::WARNING_CIRCLE, theme::ICON, Tone::Bad);
                        let bold = theme::bold(theme::BODY);
                        kit::text(ui, "Claude Code failed", bold, Some(Tone::Bad));
                    });
                    entry(app, ui, at, piece, p.text, wish);
                });
        }
        What::Text { at, is_thought } => {
            let Some(piece) = piece(app, at) else { return };
            let color = if *is_thought { p.soft } else { p.text };
            entry(app, ui, at, piece, color, wish);
        }
        What::Part { name, is_bad } => {
            let tone = if *is_bad { Tone::Bad } else { Tone::Plain };
            kit::text(ui, name, theme::medium(theme::SMALL), Some(tone));
        }
        What::Note(text) | What::Runs(text) => drop(kit::note(ui, text)),
        What::Faint(text) => drop(kit::details(ui, text)),
        What::Warn(text) => {
            let text = RichText::new(text::clean(text)).font(theme::regular(theme::SMALL));
            ui.add(Label::new(text.color(p.warn)).wrap());
        }
        What::Earlier {
            track,
            is_busy,
            is_button,
        } => {
            let label = match (is_button, is_busy) {
                (false, _) => "Loading earlier steps",
                (true, true) => "Loading",
                (true, false) => "Load earlier steps",
            };
            if earlier(app, ui, label, *is_button) {
                *wish = Some(Wish::Earlier(track.clone()));
            }
        }
        What::EarlierTalks { is_button } => {
            let label = match is_button {
                true => "Load earlier messages",
                false => "Loading earlier messages",
            };
            if earlier(app, ui, label, *is_button) {
                *wish = Some(Wish::EarlierTalks);
            }
        }
        What::Lost { track, step } => {
            kit::small_controls(ui, |ui| {
                kit::right(ui, |ui| {
                    let again = Button::new("Look again").small();
                    if ui.add(again.blocked(app.model.blocked())).clicked() {
                        *wish = Some(Wish::LookAgain(track.clone(), step.clone()));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::note(ui, "Its steps were not found.");
                    });
                });
            });
        }
        What::TypedFrom { is_busy } => typed_from(app, ui, *is_busy, wish),
        What::Talk(place) => work_talks::talk(app, ui, who, line, *place, wish),
        What::Prompt(place) => {
            let at = At {
                track: None,
                piece: *place,
            };
            let Some(piece) = piece(app, &at) else { return };
            said(ui, Actor::Human, false, |ui| {
                title(ui, Actor::Human, "You", piece.entry.at, |ui| {
                    kit::faint(ui, "in the terminal");
                });
                entry(app, ui, &at, piece, p.text, wish);
            });
        }
    }
}

pub fn piece<'a>(app: &'a App, at: &At) -> Option<&'a Piece> {
    app.work.track(&at.track)?.pieces.get(at.piece)
}

/// What somebody said, marked at its left with whose it is.
pub fn said(ui: &mut Ui, actor: Actor, is_inside: bool, contents: impl FnOnce(&mut Ui)) {
    let p = Palette::of(ui);
    let fill = match actor {
        Actor::Human => p.card,
        _ => Color32::TRANSPARENT,
    };
    let margin = match is_inside {
        true => Margin::symmetric(12, 6),
        false => message::margin(ui),
    };
    let shown = Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            contents(ui);
        });
    message::bar(ui, shown.response.rect, actor);
}

/// Who said it and when, with more about it between the two.
pub fn title(ui: &mut Ui, actor: Actor, name: &str, at: Option<u64>, more: impl FnOnce(&mut Ui)) {
    kit::line(ui, message::TITLE, |ui| {
        let color = Palette::of(ui).actor(actor);
        kit::icon_in(ui, look::actor(actor), theme::ICON, color);
        kit::right(ui, |ui| {
            when(ui, at);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let name = RichText::new(name).font(theme::bold(theme::BODY));
                ui.add(Label::new(name.color(color)).truncate());
                more(ui);
            });
        });
    });
}

pub fn when(ui: &mut Ui, at: Option<u64>) {
    if let Some(at) = at {
        kit::faint(ui, text::when(at, text::now())).on_hover_text(text::exact(at));
    }
}

fn fold(ui: &mut Ui, fold: &Fold, depth: usize) -> Response {
    let p = Palette::of(ui);
    let is_small = theme::is_small(ui);
    let color = match fold.actor {
        _ if !fold.failed.is_empty() && !fold.is_running => p.bad,
        Some(actor) => p.actor(actor),
        None => p.soft,
    };
    let title_color = match (fold.actor, fold.is_open) {
        (Some(Actor::Subagent), _) => p.actor(Actor::Subagent),
        (_, true) => p.text,
        (_, false) => p.soft,
    };
    let font = match fold.actor {
        Some(Actor::Subagent) => theme::medium(theme::BODY),
        _ => theme::regular(theme::BODY),
    };
    // Its background is painted once its height is known.
    let behind = ui.painter().add(Shape::Noop);
    let margin = if is_small { 6 } else { 16 };
    let shown = Frame::new()
        .inner_margin(Margin::symmetric(margin, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            kit::line(ui, theme::pressable(ui, 32.0) - 6.0, |ui| {
                caret(ui, fold.is_open, title_color);
                kit::icon_in(ui, fold.glyph, theme::ICON, color);
                kit::right(ui, |ui| {
                    // What happened needs the room more than when.
                    if !(is_small && depth > 0) {
                        when(ui, fold.at);
                    }
                    let small = || theme::medium(theme::SMALL);
                    if fold.is_running {
                        kit::text(ui, "Running", small(), Some(Tone::Accent));
                    }
                    if !fold.failed.is_empty() {
                        kit::text(ui, &fold.failed, small(), Some(Tone::Bad));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        let mut job = eframe::egui::text::LayoutJob::default();
                        let format = eframe::egui::TextFormat::simple;
                        job.append(&fold.title, 0.0, format(font, title_color));
                        if !fold.about.is_empty() {
                            let small = theme::regular(theme::SMALL);
                            job.append(&fold.about, 6.0, format(small, p.faint));
                        }
                        let label = Label::new(job).selectable(false);
                        ui.add(if is_small {
                            label.wrap()
                        } else {
                            label.truncate()
                        });
                    });
                });
            });
        });
    let rect = shown.response.rect;
    let response = ui.interact(rect, ui.scope_id().with("fold"), Sense::click());
    let parts = [&fold.title, &fold.about, &fold.failed];
    let parts = parts.into_iter().filter(|part| !part.is_empty());
    let mut name = parts.cloned().collect::<Vec<_>>().join(", ");
    if fold.is_running {
        name += ", running";
    }
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, fold.is_open, &name));
    if ui.is_visible() {
        kit::marks::note(ui, response.id, rect, false);
    }
    if response.hovered() {
        let radius = CornerRadius::same(theme::RADIUS);
        ui.painter()
            .set(behind, Shape::rect_filled(rect, radius, p.raised));
    }
    kit::focus_ring(ui, &response, theme::RADIUS);
    response
}

/// Points to the right, or down if it is open.
fn caret(ui: &mut Ui, is_open: bool, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    let center = rect.center();
    let points = [(-2.0, -4.0), (3.0, 0.0), (-2.0, 4.0)].map(|(x, y)| match is_open {
        true => center + Vec2::new(-y, x),
        false => center + Vec2::new(x, y),
    });
    let shape = Shape::convex_polygon(points.to_vec(), color, Stroke::NONE);
    ui.painter().add(shape);
}

/// What comes before the first line. Returns whether to load it.
fn earlier(app: &App, ui: &mut Ui, label: &str, is_button: bool) -> bool {
    let mut is_pressed = false;
    ui.vertical_centered(|ui| {
        if is_button {
            let button = Button::new(label).small().blocked(app.model.blocked());
            is_pressed = ui.add(button).clicked();
        } else {
            kit::faint(ui, label);
        }
        ui.add_space(6.0);
    });
    is_pressed
}

fn typed_from(app: &App, ui: &mut Ui, is_busy: bool, wish: &mut Option<Wish>) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
    let ends = [rect.left_center(), rect.right_center()];
    let stroke = Stroke::new(1.0, Palette::of(ui).border);
    ui.painter()
        .extend(Shape::dashed_line(&ends, stroke, 3.0, 3.0));
    let mut button = |ui: &mut Ui| {
        let label = if is_busy {
            "Loading"
        } else {
            "Look further back"
        };
        let button = Button::new(label).small().bare();
        if ui.add(button.blocked(app.model.blocked())).clicked() {
            *wish = Some(Wish::Earlier(None));
        }
    };
    let about = "Above, what was typed in the terminal is not listed yet.";
    // Beside the button there is no room for it on a small window.
    if theme::is_small(ui) {
        kit::details(ui, about);
        return button(ui);
    }
    kit::small_controls(ui, |ui| {
        kit::right(ui, |ui| {
            button(ui);
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::faint(ui, about);
            });
        });
    });
}
