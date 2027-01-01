//! The sheet itself: all of a small window, and most of a larger one.

use eframe::egui::{
    self, Align, Context, CornerRadius, Frame, Id, Label, Layout, Margin, Modal, Rect, RichText,
    Sense, Ui, UiBuilder, Vec2, vec2,
};
use murmur_proto::Failure;

use super::{Then, Viewer, Want, content::Played, load::Load, stage};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, icon_button},
    overlays::{edge, shade},
    text,
    theme::{self, Palette},
    views::painted::{self, Goes},
};

/// The widest it gets, and what it leaves free around it.
const WIDEST: f32 = 1280.0;
const AROUND: f32 = 48.0;
/// After the last letter that is written, in seconds.
const WAITS: f64 = 0.18;

/// What the contents want.
pub enum Asks {
    Goes(Goes),
    /// Opens it in the program that plays it.
    Play,
}

/// Returns whether it closes.
pub fn show(app: &mut App, ctx: &Context, viewer: &mut Viewer) -> bool {
    viewer.tend(app, ctx);
    if viewer.closes {
        return true;
    }
    let screen = ctx.content_rect();
    let is_narrow = theme::is_narrow(ctx);
    let size = match is_narrow {
        true => screen.size(),
        false => vec2(
            WIDEST.min(screen.width() - AROUND),
            screen.height() - AROUND,
        ),
    };
    let id = Id::unique("viewer");
    let modal = Modal::new(id)
        .area(Modal::default_area(id))
        .backdrop_color(shade(ctx))
        .frame(Frame::NONE)
        .show(ctx, |ui| {
            let round = if is_narrow { 0 } else { theme::DIALOG };
            Frame::new()
                .fill(Palette::of(ui).card)
                .stroke(edge(ui))
                .corner_radius(CornerRadius::same(round))
                .shadow(ui.visuals().popup_shadow)
                .show(ui, |ui| {
                    // What goes over its edge does not move it.
                    let (_, rect) = ui.allocate_space(size);
                    let inside = UiBuilder::new().max_rect(rect);
                    let mut inside = ui.new_child(inside.layout(Layout::top_down(Align::Min)));
                    inside.spacing_mut().item_spacing.y = 0.0;
                    viewer.sheet(app, &mut inside);
                });
        });
    if modal.backdrop_response.clicked() && viewer.asks.is_none() {
        viewer.leave(Then::Close);
    }
    viewer.closes
}

/// A part of the sheet with space around it.
fn part<R>(ui: &mut Ui, above: i8, below: i8, contents: impl FnOnce(&mut Ui) -> R) -> R {
    let side = if theme::is_narrow(ui.ctx()) { 16 } else { 24 };
    let margin = Margin {
        left: side,
        right: side,
        top: above,
        bottom: below,
    };
    let frame = Frame::new().inner_margin(margin);
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

impl Viewer {
    fn sheet(&mut self, app: &mut App, ui: &mut Ui) {
        stage::note_hand(ui);
        self.take_keys(app, ui);
        self.top(ui);
        if self.edit.is_none() {
            self.find_line(app, ui);
            if self.is_cut {
                part(ui, 0, 8, |ui| {
                    let words = "Only the start is shown. Save the file to have all of it.";
                    let words = RichText::new(words).font(theme::regular(theme::BODY));
                    ui.add(Label::new(words.color(Palette::of(ui).warn)).wrap());
                });
            }
        }
        let rest = ui.available_rect_before_wrap();
        let bottom = (rest.bottom() - self.below).max(rest.top() + 40.0);
        let stage = Rect::from_min_max(rest.min, egui::pos2(rest.right(), bottom));
        let asks = ui
            .scope_builder(UiBuilder::new().max_rect(stage), |ui| self.stage(app, ui))
            .inner;
        ui.advance_cursor_after_rect(stage);
        match asks {
            Some(Asks::Play) => self.play(app, ui.ctx()),
            // A page opens beside the window, and all else is in it.
            Some(Asks::Goes(goes)) => {
                let is_here = !matches!(goes, Goes::Web(_));
                if !is_here || self.edit.is_none() {
                    painted::go(app, ui, goes);
                    self.closes |= is_here;
                }
            }
            None => {}
        }
        let space = Rect::from_min_max(stage.left_bottom(), rest.max);
        let builder = UiBuilder::new().max_rect(space);
        let below = ui.scope_builder(builder.layout(Layout::top_down(Align::Min)), |ui| {
            if let Some(edit) = self.edit.as_mut().filter(|edit| edit.has_bar()) {
                part(ui, 8, 4, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    edit.bar(ui);
                });
            } else if let Some(content) = self.content.as_ref()
                && self.edit.is_none()
                && content.has_bar()
            {
                part(ui, 8, 4, |ui| content.bar(ui));
            }
            part(ui, 6, 10, |ui| self.foot(app, ui));
        });
        let below = below.response.rect.height();
        if (below - self.below).abs() > 0.5 {
            self.below = below;
            ui.ctx().request_discard("the foot has another height");
            ui.ctx().request_repaint();
        }
    }

    fn top(&mut self, ui: &mut Ui) {
        let is_narrow = theme::is_narrow(ui.ctx());
        let (height, margin) = match is_narrow {
            true => (
                52.0,
                Margin {
                    left: 16,
                    right: 4,
                    ..Margin::ZERO
                },
            ),
            false => (
                60.0,
                Margin {
                    left: 24,
                    right: 12,
                    ..Margin::ZERO
                },
            ),
        };
        let name = self.name();
        let about = match &self.edit {
            Some(_) => "Your changes make a new file".into(),
            None => {
                let size = self.file().map(|file| text::size(file.size()));
                let parts = [Some(self.kind.clone()), size, self.much.clone()];
                parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
            }
        };
        let can_find = self.edit.is_none()
            && self
                .content
                .as_ref()
                .is_some_and(|content| content.can_find());
        Frame::new().inner_margin(margin).show(ui, |ui| {
            kit::line(ui, height, |ui| {
                kit::right(ui, |ui| {
                    let close = Button::new("Close").icon(icons::X).icon_only();
                    if ui.add(close.tip("Close (Escape)")).clicked() {
                        self.leave(Then::Close);
                    }
                    if can_find {
                        let search = Button::new("Search").icon(icons::MAGNIFYING_GLASS);
                        let search = search.icon_only().tip("Search (Ctrl+F)");
                        if ui.add(search).clicked() {
                            self.open_find();
                        }
                    }
                    let size = vec2(ui.available_width(), 42.0);
                    ui.allocate_ui_with_layout(size, Layout::top_down(Align::Min), |ui| {
                        ui.set_width(size.x);
                        ui.spacing_mut().item_spacing.y = 1.0;
                        let line = text::one_line(&name, 120);
                        let title = kit::text(ui, line, theme::medium(theme::HEADING), None);
                        title.on_hover_text(text::one_line(&name, 400));
                        kit::faint(ui, about);
                    });
                });
            });
        });
    }

    fn find_line(&mut self, app: &App, ui: &mut Ui) {
        let Some(find) = &mut self.find else {
            return;
        };
        let wants = self.wants == Some(Want::Find);
        let count = match find.hits {
            0 if !find.words.is_empty() && find.looked == find.words => "Not found".into(),
            0 => String::new(),
            hits => format!("{} of {hits}", find.hit + 1),
        };
        let (mut by, mut closes) = (0, false);
        let is_changed = part(ui, 4, 8, |ui| {
            kit::line(ui, theme::pressable(ui, 44.0), |ui| {
                kit::right(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    closes = icon_button(ui, icons::X, "Close the search").clicked();
                    let next = Button::new("The next one")
                        .icon(icons::ARROW_DOWN)
                        .icon_only();
                    if ui.add(next.tip("The next one (Enter)")).clicked() {
                        by = 1;
                    }
                    let before = Button::new("The one before")
                        .icon(icons::ARROW_UP)
                        .icon_only();
                    if ui.add(before.tip("The one before (Shift+Enter)")).clicked() {
                        by = -1;
                    }
                    ui.add_space(6.0);
                    ui.scope(|ui| {
                        ui.set_min_width(64.0);
                        kit::faint(ui, count);
                    });
                    ui.add_space(6.0);
                    let layout = Layout::left_to_right(Align::Center);
                    ui.with_layout(layout, |ui| {
                        let field = Field::new("viewer find", "Search in this file");
                        let field = field.icon(icons::MAGNIFYING_GLASS);
                        let response = field.show(ui, &mut find.words);
                        if wants {
                            response.request_focus();
                        }
                        response.changed()
                    })
                    .inner
                })
            })
        });
        if wants {
            self.wants = None;
        }
        let now = ui.input(|input| input.time);
        if is_changed {
            find.at = Some(now + WAITS);
        }
        // A large file is looked through once the writing stops for a moment.
        if let Some(at) = find.at {
            if now >= at {
                find.at = None;
                self.find_now(app, ui);
            } else {
                let waits = std::time::Duration::from_secs_f64(at - now);
                ui.ctx().request_repaint_after(waits);
            }
        }
        if by != 0 {
            self.step_find(by);
        }
        if closes {
            self.close_find(app, ui);
        }
    }

    fn stage(&mut self, app: &App, ui: &mut Ui) -> Option<Asks> {
        if let Some(edit) = &mut self.edit {
            return edit.show(app, ui).map(Asks::Goes);
        }
        let (name, is_asked) = (self.name(), self.is_asked());
        if let Some(content) = &mut self.content {
            return content.show(app, ui, &name, is_asked);
        }
        let all = ui.available_rect_before_wrap();
        ui.painter().rect_filled(all, 0.0, Palette::of(ui).page);
        match &self.failure {
            Some(failure) => {
                if lost(ui, all, failure, 0) {
                    self.begin();
                    ui.ctx().request_repaint();
                }
            }
            None => centred(ui, all, "opening", |ui| {
                kit::loading(ui, "Opening the file")
            }),
        }
        debug_assert!(self.failure.is_some() || !matches!(self.load, Load::Done));
        ui.advance_cursor_after_rect(all);
        None
    }
}

/// Something small in the middle of a place.
fn centred<R>(
    ui: &mut Ui,
    place: Rect,
    salt: impl std::hash::Hash + std::fmt::Debug,
    contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.scope_id().with(("centred", salt));
    let height: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(120.0);
    let size = Vec2::new((place.width() - 32.0).clamp(40.0, 480.0), height);
    let inside = Rect::from_center_size(place.center(), size);
    let layout = Layout::top_down(Align::Center);
    let builder = UiBuilder::new().id_salt(id).max_rect(inside).layout(layout);
    let mut child = ui.new_child(builder);
    child.spacing_mut().item_spacing.y = 8.0;
    let shown = contents(&mut child);
    let now = child.min_rect().height();
    if (now - height).abs() > 0.5 {
        ui.data_mut(|data| data.insert_temp(id, now));
        ui.ctx().request_repaint();
    }
    shown
}

/// Why something cannot be shown. Returns whether the Human tries again.
pub(super) fn lost(ui: &mut Ui, place: Rect, failure: &Failure, salt: usize) -> bool {
    ui.painter().rect_filled(place, 0.0, Palette::of(ui).page);
    centred(ui, place, ("lost", salt), |ui| {
        crate::overlays::failure_lines(ui, failure);
        ui.add(Button::new("Try again")).clicked()
    })
}

pub(super) fn words(ui: &mut Ui, words: &str) {
    let all = ui.available_rect_before_wrap();
    ui.painter().rect_filled(all, 0.0, Palette::of(ui).page);
    centred(ui, all, "words", |ui| kit::note(ui, words));
    ui.allocate_rect(all, Sense::hover());
}

/// The window plays nothing by itself, but the system has programs that do.
pub(super) fn played(ui: &mut Ui, played: Played, is_asked: bool) -> Option<Asks> {
    let all = ui.available_rect_before_wrap();
    ui.painter().rect_filled(all, 0.0, Palette::of(ui).page);
    let is_pressed = centred(ui, all, "played", |ui| {
        kit::note(
            ui,
            match played.is_video {
                true => "This window cannot play a video.",
                false => "This window cannot play a sound.",
            },
        );
        let button = Button::new("Open in its program").primary();
        ui.add(button.blocked(is_asked.then_some("It is opening")))
            .clicked()
    });
    ui.allocate_rect(all, Sense::hover());
    is_pressed.then_some(Asks::Play)
}
