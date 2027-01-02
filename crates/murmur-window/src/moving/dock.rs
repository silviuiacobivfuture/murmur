//! The places for a lifted agent, at the bottom of the window, and the agent at the
//! pointer.

use eframe::egui::{
    self, Align2, Area, Context, CornerRadius, Frame, Id, Label, Margin, Order, Pos2, Rect,
    RichText, ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, vec2,
};

use super::{Place, Target, drawn};
use crate::{
    app::App,
    icons, kit,
    theme::{self, Palette, Tone},
};

/// The width of the places, and the narrowest one.
const WIDEST: f32 = 960.0;
const LEAST: f32 = 210.0;
const HEIGHT: f32 = 60.0;
/// So near to an edge the list scrolls on.
const EDGE: f32 = 28.0;

pub fn show(app: &mut App, ctx: &Context) {
    let Some(held) = &app.moving.held else { return };
    let (who, at, is_touch) = (held.who.clone(), held.at, held.is_touch);
    let title = app.model.title(&who);
    let targets = app.targets(&who);
    let mut over = None;
    let before = held.over.clone();
    let screen = ctx.content_rect();
    let dock = Area::new(Id::unique("moving"))
        .order(Order::Foreground)
        .anchor(Align2::CENTER_BOTTOM, Vec2::ZERO)
        .interactable(false)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            let small = theme::is_narrow(ui.ctx());
            let pad = if small { 16.0 } else { 24.0 };
            let width = (screen.width() - 2.0 * pad).min(WIDEST);
            let side = (screen.width() - width) / 2.0;
            let round = CornerRadius {
                nw: theme::DIALOG,
                ne: theme::DIALOG,
                ..CornerRadius::ZERO
            };
            Frame::new()
                .fill(p.raised)
                .corner_radius(round)
                .shadow(ui.visuals().popup_shadow)
                .inner_margin(Margin::symmetric(0, 20))
                .show(ui, |ui| {
                    ui.set_width(screen.width());
                    let mut inside = ui.available_rect_before_wrap();
                    inside.min.x += side;
                    inside.max.x = inside.min.x + width;
                    let inside = egui::UiBuilder::new().max_rect(inside);
                    ui.scope_builder(inside, |ui| {
                        let area = ScrollArea::vertical()
                            .max_height(screen.height() * 0.6)
                            .vertical_scroll_offset(app.moving.scrolled)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 8.0;
                                let mut draw = Places {
                                    at,
                                    before: before.as_ref(),
                                    over: &mut over,
                                    in_line: match small {
                                        true => 2,
                                        false => ((width + 8.0) / (LEAST + 8.0)).floor() as usize,
                                    },
                                };
                                contents(ui, &title, &targets, &mut draw, is_touch);
                            });
                        let (seen, long) = (area.inner_rect, area.content_size.y);
                        let most = (long - seen.height()).max(0.0);
                        let by = match at.y {
                            y if y > seen.bottom() - EDGE => 10.0,
                            y if y > seen.top() && y < seen.top() + EDGE => -10.0,
                            _ => 0.0,
                        };
                        let next = (app.moving.scrolled + by).clamp(0.0, most);
                        if next != app.moving.scrolled {
                            app.moving.scrolled = next;
                            ui.ctx().request_repaint();
                        }
                    });
                });
            p.accent
        });
    let is_below = dock.response.rect.contains(at);
    // A room on the map takes it as well.
    if over.is_none() && !is_below {
        over = drawn(ctx, |drawn| {
            let hit = drawn.rooms.iter().find(|(rect, _)| rect.contains(at))?;
            Some((Place::Room(hit.1.clone()), hit.0))
        })
        .map(|(place, rect)| {
            let is_possible = |one: &Target| one.place == place && one.why.is_none();
            if targets.iter().any(is_possible) {
                let painter = ctx.layer_painter(egui::LayerId::background());
                edge(&painter, rect, dock.inner);
            }
            place
        });
    }
    if let Some(held) = &mut app.moving.held {
        held.over = over;
    }
    ghost(ctx, &title, at, is_touch);
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
}

fn edge(painter: &egui::Painter, rect: Rect, accent: egui::Color32) {
    let round = CornerRadius::same(theme::RADIUS);
    painter.rect_stroke(rect, round, Stroke::new(2.0, accent), StrokeKind::Inside);
}

struct Places<'a> {
    at: Pos2,
    before: Option<&'a Place>,
    over: &'a mut Option<Place>,
    in_line: usize,
}

fn contents(ui: &mut Ui, title: &str, targets: &[Target], draw: &mut Places<'_>, is_touch: bool) {
    let of = |is_room: bool| {
        let all = targets.iter();
        all.filter(move |one| matches!(one.place, Place::Room(_)) == is_room)
            .collect::<Vec<_>>()
    };
    let (rooms, projects) = (of(true), of(false));
    if rooms.is_empty() {
        kit::note(
            ui,
            "This machine serves no other room yet. Choose “Move to a room” in the menu of the \
             agent to see all your rooms.",
        );
    } else {
        group(ui, &format!("Move {title} to"), &rooms, draw);
    }
    if !projects.is_empty() {
        ui.add_space(8.0);
        group(ui, "Or give it a project", &projects, draw);
    }
    ui.add_space(8.0);
    let help = match is_touch {
        true => "Let go anywhere else to leave it here.",
        false => "Let go anywhere else, or press Esc, to leave it here.",
    };
    let color = Palette::of(ui).soft;
    let help = RichText::new(help).font(theme::regular(theme::SMALL));
    ui.add(Label::new(help.color(color)).wrap());
}

fn group(ui: &mut Ui, name: &str, targets: &[&Target], draw: &mut Places<'_>) {
    kit::text(ui, name, theme::medium(theme::BODY), None);
    let count = draw.in_line.max(1);
    let wide = (ui.available_width() - 8.0 * (count - 1) as f32) / count as f32;
    for line in targets.chunks(count) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for target in line {
                place(ui, target, wide, draw);
            }
        });
    }
}

fn place(ui: &mut Ui, target: &Target, width: f32, draw: &mut Places<'_>) {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(width, HEIGHT), Sense::hover());
    let is_possible = target.why.is_none();
    if rect.intersect(ui.clip_rect()).contains(draw.at) {
        *draw.over = Some(target.place.clone());
    }
    let round = CornerRadius::same(theme::RADIUS);
    if is_possible {
        ui.painter().rect_filled(rect, round, p.page);
        if draw.before == Some(&target.place) {
            edge(ui.painter(), rect, p.accent);
        }
    }
    let (glyph, color) = match (&target.place, &target.mark) {
        (Place::Project(_), _) => (icons::CHECKS, p.soft),
        (_, Some(_)) => (icons::STACK, p.guest),
        _ => (icons::STACK, p.soft),
    };
    let across = egui::Layout::left_to_right(egui::Align::Center);
    let inside = egui::UiBuilder::new()
        .max_rect(rect.shrink2(vec2(12.0, 6.0)))
        .layout(across);
    let ui = &mut ui.new_child(inside);
    ui.spacing_mut().item_spacing.x = 12.0;
    kit::icon_in(ui, glyph, theme::ICON_LIST, color);
    let about = target.why.as_ref().or(target.mark.as_ref());
    let about = about.or(target.about.as_ref());
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        let small = theme::regular(theme::SMALL);
        let color = match (&target.why, &target.mark) {
            (None, Some(_)) => p.guest,
            _ => p.soft,
        };
        let about = about.map(|about| {
            let mut job =
                egui::text::LayoutJob::simple(about.clone(), small, color, ui.available_width());
            job.wrap.max_rows = 2;
            ui.painter().layout_job(job)
        });
        let tall = 20.0 + about.as_ref().map_or(0.0, |about| about.size().y);
        ui.add_space(((ui.available_height() - tall) / 2.0).max(0.0));
        let tone = (!is_possible).then_some(Tone::Plain);
        kit::text(ui, &target.name, theme::medium(theme::BODY), tone);
        if let Some(about) = about {
            ui.add(Label::new(about));
        }
    });
}

/// Above a finger, which would cover it.
fn ghost(ctx: &Context, title: &str, at: Pos2, is_touch: bool) {
    let by = if is_touch { -60.0 } else { 12.0 };
    let screen = ctx.content_rect();
    Area::new(Id::unique("lifted agent"))
        .order(Order::Tooltip)
        .fixed_pos(at + vec2(10.0, by))
        .constrain_to(screen.shrink(8.0))
        .interactable(false)
        .show(ctx, |ui| {
            let p = Palette::of(ui);
            Frame::new()
                .fill(p.ink)
                .corner_radius(CornerRadius::same(20))
                .inner_margin(Margin {
                    left: 10,
                    right: 14,
                    top: 9,
                    bottom: 9,
                })
                .show(ui, |ui| {
                    ui.set_max_width(216.0);
                    kit::line(ui, 22.0, |ui| {
                        kit::icon_in(ui, icons::ROBOT, 18.0, p.on_ink);
                        kit::text_in(ui, title, theme::medium(theme::BODY), p.on_ink);
                    });
                });
        });
}
