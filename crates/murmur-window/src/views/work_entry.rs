//! One line of an agent's work: something that was said, a tool and its result,
//! or what helps to see more. All texts are from a transcript, which anybody
//! could have written. They are only ever shown as text.

use eframe::egui::{
    Align, Color32, CornerRadius, FontId, Frame, Label, Layout, Margin, Rect, Response, RichText,
    Role, ScrollArea, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2,
};
use murmur_core::Address;

use super::{
    message, message_between as between,
    painted::{self, Goes},
    work_lines::{At, Fold, Line, What},
    work_talks,
    work_text::{TALLEST, entry},
};
use crate::{
    app::App,
    herdr::{entry as herdr_entry, look as look_of_herdr},
    icons,
    kit::{self, Button},
    looks::Whose,
    text,
    theme::{self, Actor, Palette, Tone},
    work::{
        change::{self, Change},
        track::{Id, Piece},
    },
};

/// More lines of a change would make the window slow.
const MOST_LINES: usize = 600;

/// What the Human asked for on a line.
pub enum Wish {
    Toggle(String),
    /// More of a long text.
    More(Id, String),
    LookAgain(Id, String),
    Earlier(Id),
    EarlierTalks,
    /// Sends a text for a subagent through its agent.
    Through(String),
    Go(Goes),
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
pub fn space(ui: &Ui, depth: usize) -> f32 {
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
    let left = line.left() + space(ui, depth) + indent(ui).0;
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
            who: said_by,
            name,
            about,
            at,
        } => {
            let Some(piece) = piece(app, at) else { return };
            let is_inside = !line.rails.is_empty();
            let mine = (*actor == Actor::Human && !is_inside)
                .then_some((Whose::Me, piece.entry.text.as_str()));
            let is_other = matches!(actor, Actor::Peer | Actor::Guest);
            let words = |ui: &mut Ui| {
                if is_other {
                    between::mark(ui, "From another agent");
                }
                let time = piece.entry.at;
                title(ui, said_by.whose, name, time, |ui| {
                    kit::owner_mark(ui, said_by);
                    if !about.is_empty() {
                        kit::faint(ui, about);
                    }
                });
                entry(app, ui, at, piece, p.text, wish);
            };
            match is_other {
                true => between::outlined(ui, said_by.whose, words),
                false => drop(message::said(ui, mine, words)),
            }
        }
        What::Fault(at) => {
            let Some(piece) = piece(app, at) else { return };
            ui.spacing_mut().item_spacing.y = 4.0;
            kit::line(ui, 22.0, |ui| {
                kit::icon(ui, icons::WARNING_CIRCLE, theme::ICON, Tone::Bad);
                let bold = theme::bold(theme::BODY);
                kit::text(ui, "Claude Code failed", bold, Some(Tone::Bad));
            });
            entry(app, ui, at, piece, p.text, wish);
        }
        What::Text { at, is_thought } => {
            let Some(piece) = piece(app, at) else { return };
            let color = if *is_thought { p.soft } else { p.text };
            entry(app, ui, at, piece, color, wish);
        }
        What::Change(at) => {
            let change = piece(app, at).and_then(|piece| piece.change.as_ref());
            if let Some(change) = change {
                changed(ui, change);
            }
        }
        What::Sent(at) => {
            let words = piece(app, at).and_then(|piece| change::sent(&piece.entry.text));
            let whose = app.model.look_of(who, None).whose;
            between::outlined(ui, whose, |ui| {
                let words = words.unwrap_or("It has no text.");
                if let Some(goes) = painted::show(app, ui, words, "") {
                    *wish = Some(Wish::Go(goes));
                }
            });
        }
        What::Told(told) => super::subagent::told_line(app, ui, who, told, wish),
        What::Part { name, is_bad } => {
            let tone = if *is_bad { Tone::Bad } else { Tone::Plain };
            kit::text(ui, name, theme::medium(theme::SMALL), Some(tone));
        }
        What::Note(text) | What::Runs(text) => drop(kit::note(ui, text)),
        What::Spoken(text) => {
            if let Some(goes) = painted::show(app, ui, text, "") {
                *wish = Some(Wish::Go(goes));
            }
        }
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
            message::said(ui, Some((Whose::Me, &piece.entry.text)), |ui| {
                title(ui, Whose::Me, "You", piece.entry.at, |ui| {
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

/// Who said it and when, with more about it between the two.
pub fn title(ui: &mut Ui, whose: Whose, name: &str, at: Option<u64>, more: impl FnOnce(&mut Ui)) {
    kit::line(ui, 22.0, |ui| {
        let color = whose.color(&Palette::of(ui));
        kit::who_icon(ui, whose, theme::ICON);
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

/// The lines of a change. A long one can be scrolled.
fn changed(ui: &mut Ui, change: &Change) {
    kit::well(ui, |ui| {
        let area = ScrollArea::vertical().id_salt("change");
        let area = area.max_height(TALLEST - 16.0).auto_shrink([false, true]);
        area.show(ui, |ui| {
            let (lines, rest) = change.lines.split_at(change.lines.len().min(MOST_LINES));
            kit::changed(ui, lines, &FontId::monospace(theme::SMALL));
            if !rest.is_empty() {
                kit::note(ui, "It goes on. The input below has all of it.");
            }
        });
    });
}

fn fold(ui: &mut Ui, fold: &Fold, depth: usize) -> Response {
    let p = Palette::of(ui);
    let is_small = theme::is_small(ui);
    let color = match fold.actor {
        _ if !fold.waits.is_empty() => p.warn,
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
                    if !fold.waits.is_empty() {
                        kit::text(ui, fold.waits, small(), Some(Tone::Warn));
                    } else if fold.is_running {
                        kit::text(ui, "Running", small(), Some(Tone::Agent));
                    } else if fold.is_done {
                        kit::icon(ui, icons::CHECK, theme::ICON_SMALL, Tone::Plain);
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
    let name = fold.words();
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
    let mut button = |ui: &mut Ui| {
        let label = if is_busy {
            "Loading"
        } else {
            "Look further back"
        };
        let button = Button::new(label).small();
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
