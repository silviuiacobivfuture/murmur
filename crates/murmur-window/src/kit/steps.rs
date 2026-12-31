//! Roles as chips, and the steps to set something up.

use eframe::egui::{Align, Align2, Role, Sense, Ui, Vec2, WidgetInfo, accesskit, pos2, vec2};

use super::{icon, indented, text};
use crate::{
    icons,
    theme::{self, Palette, Tone},
};

/// Roles that are only shown. In a line that is laid out from the right, the
/// first one is outermost.
pub fn role_chips(ui: &mut Ui, names: &[&str]) {
    ui.spacing_mut().item_spacing.x = 16.0;
    for name in names {
        chip(ui, name, None, 20.0, Sense::hover());
    }
}

/// Roles to choose from, any number of them. Returns the one that was pressed
/// and whether it is chosen now. `who` is whose roles they are.
pub fn role_choice<'a>(
    ui: &mut Ui,
    who: &str,
    names: &[&'a str],
    chosen: &[&str],
    blocked: Option<&str>,
) -> Option<(&'a str, bool)> {
    let mut pressed = None;
    let height = theme::pressable(ui, theme::CONTROL);
    ui.spacing_mut().item_spacing = vec2(16.0, 0.0);
    for name in names {
        let is_on = chosen.contains(name);
        let sense = match blocked {
            Some(_) => Sense::focusable_noninteractive(),
            None => Sense::click(),
        };
        let mut response = chip(ui, name, Some(is_on), height, sense);
        let enabled = blocked.is_none();
        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, enabled, is_on, *name));
        let about = format!("Role of {who}");
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_description(about));
        super::ring_around(ui, &response, 6);
        if let Some(reason) = blocked {
            response = super::tip(response, reason);
        }
        if response.clicked() {
            pressed = Some((*name, !is_on));
        }
    }
    pressed
}

fn chip(
    ui: &mut Ui,
    name: &str,
    is_on: Option<bool>,
    height: f32,
    sense: Sense,
) -> eframe::egui::Response {
    let p = Palette::of(ui);
    let color = if is_on == Some(true) { p.text } else { p.soft };
    let font = match is_on {
        Some(_) => theme::BODY,
        None => theme::SMALL,
    };
    let painter = ui.painter();
    let word = painter.layout_no_wrap(name.into(), theme::medium(font), color);
    let sign = is_on.map_or(0.0, |_| theme::ICON_SMALL + 5.0);
    let size = vec2(word.size().x + sign, height);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if is_on.is_none() {
        response.widget_info(|| WidgetInfo::labeled(Role::Label, true, name));
    }
    let color = match is_on.is_some() && response.hovered() {
        true => p.text,
        false => color,
    };
    let painter = ui.painter();
    // The sign shows it without relying on the colour.
    if let Some(is_on) = is_on {
        let glyph = if is_on { icons::CHECK } else { icons::PLUS };
        let at = rect.left_center();
        let font = theme::icon(theme::ICON_SMALL);
        painter.text(at, Align2::LEFT_CENTER, glyph, font, color);
    }
    let top = rect.center().y - word.size().y / 2.0;
    painter.galley(pos2(rect.left() + sign, top), word, color);
    response
}

/// How large the sign before a step is.
const SIGN: f32 = 24.0;

/// How far a step is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Went {
    Done,
    Now,
    Failed,
    /// Not yet to be filled in, so its controls are not shown.
    Later,
    /// Not its turn, but it can be done already.
    Open,
    /// The same without a place in the order.
    Optional,
}

pub struct Step<'a> {
    pub title: &'a str,
    pub went: Went,
    /// A few words on how it went.
    pub said: Option<&'a str>,
}

/// The steps one below the other. `body` shows the controls of each that is not
/// for later, by its place in the list.
pub fn steps(ui: &mut Ui, list: &[Step<'_>], mut body: impl FnMut(&mut Ui, usize)) {
    ui.spacing_mut().item_spacing.y = 8.0;
    for (index, step) in list.iter().enumerate() {
        step.show(ui, index);
        if step.went != Went::Later {
            indented(ui, SIGN + 12.0, |ui| body(ui, index));
        }
        ui.add_space(12.0);
    }
}

impl Step<'_> {
    fn show(&self, ui: &mut Ui, index: usize) {
        let state = match self.went {
            Went::Done => ", Done",
            Went::Failed => ", Problem",
            _ => "",
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            match self.went {
                Went::Done => _ = icon(ui, icons::CHECK_CIRCLE, SIGN, Tone::Good),
                Went::Failed => _ = icon(ui, icons::WARNING_CIRCLE, SIGN, Tone::Bad),
                Went::Optional => _ = icon(ui, icons::CIRCLE_DASHED, SIGN, Tone::Plain),
                _ => number(ui, index + 1, self.went == Went::Now),
            }
            ui.spacing_mut().item_spacing.x = 8.0;
            let (font, tone) = match self.went {
                Went::Later => (theme::regular(theme::BODY), Some(Tone::Plain)),
                _ => (theme::medium(theme::BODY), None),
            };
            let title = text(ui, self.title, font, tone);
            let name = format!("{}{state}", self.title);
            title.widget_info(|| WidgetInfo::labeled(Role::Heading, true, &name));
            if matches!(self.went, Went::Now | Went::Failed) {
                ui.ctx().accesskit_node_builder(title.id, |node| {
                    node.set_aria_current(accesskit::AriaCurrent::Step);
                });
            }
            if let Some(said) = self.said {
                let tone = match self.went {
                    Went::Failed => Tone::Bad,
                    _ => Tone::Plain,
                };
                text(ui, said, theme::regular(theme::SMALL), Some(tone));
            }
        });
    }
}

fn number(ui: &mut Ui, number: usize, is_now: bool) {
    let p = Palette::of(ui);
    let (fill, color) = match is_now {
        true => (p.accent, p.on_accent),
        false => (super::button::raised(ui), p.soft),
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(SIGN), Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(rect.center(), SIGN / 2.0, fill);
    let middle = Align2([Align::Center, Align::Center]);
    let font = theme::bold(theme::SMALL);
    painter.text(rect.center(), middle, number.to_string(), font, color);
}
