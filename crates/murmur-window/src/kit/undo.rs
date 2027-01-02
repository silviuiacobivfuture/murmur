//! A menu of actions, and the line that takes the last one back.

use eframe::egui::{
    Align, Align2, Area, Context, CornerRadius, Frame, Id, Key, Label, LayerId, Layout, Margin,
    Modifiers, Order, Popup, PopupKind, Pos2, Response, Role, ScrollArea, Ui, accesskit,
    containers::menu::menu_style, vec2,
};

use super::{Button, icon, icon_button, menu};
use crate::{
    icons,
    theme::{self, Palette, Tone},
};

/// How long the line stays, in seconds.
const LASTS: f64 = 12.0;

/// One action of a menu.
pub struct Entry<'a> {
    pub glyph: &'a str,
    pub name: &'a str,
    pub about: &'a str,
    /// Why it cannot be done now, shown in place of `about`.
    pub blocked: Option<&'a str>,
}

/// A button with a menu of actions. Returns the place of the one to do.
pub fn action_menu(ui: &mut Ui, id: &str, name: &str, entries: &[Entry<'_>]) -> Option<usize> {
    let open = ui
        .push_id(id, |ui| icon_button(ui, icons::DOTS_THREE_VERTICAL, name))
        .inner;
    actions(&open, entries)
}

/// The menu of actions that a button opens. Returns the place of the one to do.
pub fn actions(open: &Response, entries: &[Entry<'_>]) -> Option<usize> {
    list(Popup::menu(open), false, entries, |_| {})
}

/// The same at a place, below a title. `takes_focus` marks the first one that can be done, for the keys.
pub fn actions_at(
    ctx: &Context,
    at: Pos2,
    is_open: &mut bool,
    takes_focus: bool,
    entries: &[Entry<'_>],
    title: impl FnOnce(&mut Ui),
) -> Option<usize> {
    let popup = Popup::new(
        Id::unique("actions"),
        ctx.clone(),
        at,
        LayerId::background(),
    )
    .kind(PopupKind::Menu)
    .layout(Layout::top_down_justified(Align::Min))
    .style(menu_style)
    .open_bool(is_open);
    list(popup, takes_focus, entries, title)
}

fn list(
    popup: Popup<'_>,
    mut takes_focus: bool,
    entries: &[Entry<'_>],
    title: impl FnOnce(&mut Ui),
) -> Option<usize> {
    let mut chosen = None;
    popup.show(|ui| {
        menu(ui);
        title(ui);
        // In a low window the last entries are reached by scrolling.
        let tallest = (ui.ctx().content_rect().height() - 80.0).max(120.0);
        ScrollArea::vertical().max_height(tallest).show(ui, |ui| {
            for (index, entry) in entries.iter().enumerate() {
                let words = [entry.name, entry.blocked.unwrap_or(entry.about)];
                let enabled = entry.blocked.is_none();
                let role = Role::MenuItem;
                let id = ui.next_auto_id();
                if super::menu::entry(ui, role, false, enabled, Some(entry.glyph), words) {
                    chosen = Some(index);
                }
                if enabled && std::mem::take(&mut takes_focus) {
                    ui.memory_mut(|memory| memory.request_focus(id));
                }
            }
        });
    });
    chosen
}

/// Says what was done, and how to take it back.
pub struct Undo {
    words: String,
    /// It opens what it is about, and nothing is taken back.
    opens: bool,
    until: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Undone {
    /// It has to be taken back.
    Back,
    /// It stays as it is, and the line is over.
    Kept,
}

impl Undo {
    pub fn new(words: impl Into<String>) -> Self {
        Self {
            words: words.into(),
            opens: false,
            until: None,
        }
    }

    /// Its button opens something instead.
    pub fn to_open(words: impl Into<String>) -> Self {
        Self {
            opens: true,
            ..Self::new(words)
        }
    }

    /// Lies above everything else until it returns something.
    pub fn show(&mut self, ctx: &Context) -> Option<Undone> {
        let now = ctx.input(|input| input.time);
        let is_new = self.until.is_none();
        let until = *self.until.get_or_insert(now + LASTS);
        let screen = ctx.content_rect();
        let up = match screen.width() < theme::NARROW_WINDOW {
            true => 72.0,
            false => 24.0,
        };
        let mut done = None;
        let name = Id::unique("undo");
        let new = || Area::new(name).order(Order::Foreground);
        let area = super::above_foot(ctx, new(), name)
            .unwrap_or_else(|| new().anchor(Align2::CENTER_BOTTOM, vec2(0.0, -up)))
            .show(ctx, |ui| {
                ui.set_max_width(screen.width() - 24.0);
                let p = Palette::of(ui);
                let frame = Frame::new()
                    .fill(p.raised)
                    .corner_radius(CornerRadius::same(theme::ROUND))
                    .shadow(ui.visuals().popup_shadow)
                    .inner_margin(Margin {
                        left: 14,
                        right: 8,
                        top: 8,
                        bottom: 8,
                    });
                frame.show(ui, |ui| done = self.line(ui, is_new, screen.width()));
            });
        if done.is_some() {
            return done;
        }
        if now < until {
            let left = std::time::Duration::from_secs_f64(until - now);
            ctx.request_repaint_after(left);
            return None;
        }
        // Nobody loses it while reaching for it.
        if area.response.contains_pointer() {
            self.until = Some(now + LASTS);
            return None;
        }
        Some(Undone::Kept)
    }

    fn line(&self, ui: &mut Ui, is_new: bool, width: f32) -> Option<Undone> {
        let mut done = None;
        super::controls(ui, |ui| {
            icon(ui, icons::CHECK, theme::ICON, Tone::Good);
            // Its buttons keep their room, and long words go on below.
            let (font, color) = (theme::regular(theme::BODY), Palette::of(ui).text);
            let words = self.words.clone();
            let words = ui.painter().layout(words, font, color, width - 234.0);
            let said = ui.add(Label::new(words));
            ui.ctx().accesskit_node_builder(said.id, |node| {
                node.set_live(accesskit::Live::Polite);
            });
            let button = match self.opens {
                true => Button::new("Open").icon(icons::CHAT_TEXT),
                false => Button::new("Undo").icon(icons::ARROW_BEND_UP_LEFT),
            };
            let button = ui.add(button);
            // What had the focus is often gone.
            if is_new && !self.opens {
                button.request_focus();
            }
            if button.clicked() {
                done = Some(Undone::Back);
            }
            let dismiss = icon_button(ui, icons::X, "Dismiss");
            let has_focus = button.has_focus() || dismiss.has_focus();
            let escaped =
                has_focus && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
            if dismiss.clicked() || escaped {
                done = Some(Undone::Kept);
            }
        });
        done
    }
}
