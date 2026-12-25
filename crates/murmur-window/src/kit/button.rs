use eframe::egui::{
    self, Color32, CornerRadius, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
    WidgetInfo,
};

use crate::theme::{self, CONTROL, Palette, RADIUS};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Danger,
    Bare,
}

/// A button that explains itself: an icon, a word, its shortcut, and the reason
/// when it cannot be used.
pub struct Button<'a> {
    glyph: Option<&'a str>,
    label: &'a str,
    /// For screen readers, where the word alone does not say enough.
    name: Option<&'a str>,
    look: Look,
    tip: Option<&'a str>,
    /// Why it cannot be used now.
    blocked: Option<&'a str>,
    icon_only: bool,
    height: f32,
}

impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            glyph: None,
            label,
            name: None,
            look: Look::Plain,
            tip: None,
            blocked: None,
            icon_only: false,
            height: CONTROL,
        }
    }

    pub fn icon(mut self, glyph: &'a str) -> Self {
        self.glyph = Some(glyph);
        self
    }

    /// The one main action of a view.
    pub fn primary(mut self) -> Self {
        self.look = Look::Primary;
        self
    }

    /// An action that takes something away.
    pub fn danger(mut self) -> Self {
        self.look = Look::Danger;
        self
    }

    pub fn bare(mut self) -> Self {
        self.look = Look::Bare;
        self
    }

    pub fn small(mut self) -> Self {
        self.height = 26.0;
        self
    }

    pub fn named(mut self, name: &'a str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }

    pub fn blocked(mut self, reason: Option<&'a str>) -> Self {
        self.blocked = reason;
        self
    }
}

/// A button without a visible word. The name is shown as a tooltip.
pub fn icon_button(ui: &mut Ui, glyph: &str, name: &str) -> Response {
    let mut button = Button::new(name).icon(glyph).bare().tip(name);
    button.icon_only = true;
    ui.add(button)
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        let enabled = self.blocked.is_none() && ui.is_enabled();
        let small = self.height < CONTROL;
        let font = theme::medium(if small { theme::SMALL } else { theme::BODY });
        let size = if small { 15.0 } else { 16.0 };
        // Colours are set when painting, once it is known whether it is hovered.
        let unset = Color32::PLACEHOLDER;
        let glyph = self.glyph.map(|glyph| {
            ui.painter()
                .layout_no_wrap(glyph.into(), theme::icon(size), unset)
        });
        let label =
            (!self.icon_only).then(|| ui.painter().layout_no_wrap(self.label.into(), font, unset));

        let gap = if glyph.is_some() && label.is_some() {
            7.0
        } else {
            0.0
        };
        let content = glyph.as_ref().map_or(0.0, |galley| galley.size().x)
            + gap
            + label.as_ref().map_or(0.0, |galley| galley.size().x);
        let padding = match (self.icon_only, small) {
            (true, _) => 8.0,
            (false, true) => 9.0,
            (false, false) => 13.0,
        };
        let width = (content + 2.0 * padding).max(self.height);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, self.height), sense);
        let name = self.name.unwrap_or(self.label);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));

        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let (mut fill, line, mut color) = match self.look {
            Look::Primary => (p.accent, Color32::TRANSPARENT, p.on_accent),
            Look::Danger => (p.wash(theme::Tone::Bad), Color32::TRANSPARENT, p.bad),
            Look::Plain => (p.raised, p.line, p.text),
            Look::Bare => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.soft),
        };
        if !enabled {
            fill = if self.look == Look::Bare {
                fill
            } else {
                p.raised
            };
            color = p.faint;
        } else if hovered || pressed {
            fill = match self.look {
                Look::Bare => p.raised,
                _ => fill.lerp_to_gamma(p.text, if pressed { 0.16 } else { 0.08 }),
            };
        }
        let radius = CornerRadius::same(RADIUS);
        let painter = ui.painter();
        painter.rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0, line),
            StrokeKind::Inside,
        );
        let mut x = rect.center().x - content / 2.0;
        for galley in [glyph, label].into_iter().flatten() {
            let size = galley.size();
            painter.galley(egui::pos2(x, rect.center().y - size.y / 2.0), galley, color);
            x += size.x + gap;
        }
        if self.look == Look::Primary && response.has_focus() {
            // The ring must stay visible on a button in the same colour.
            painter.rect_stroke(
                rect.shrink(2.0),
                radius,
                Stroke::new(2.0, p.on_accent),
                StrokeKind::Inside,
            );
        }
        super::focus_ring(ui, &response, RADIUS);
        match (self.blocked, self.tip) {
            (Some(reason), _) => response.on_hover_text(reason),
            (None, Some(tip)) => response.on_hover_text(tip),
            (None, None) => response,
        }
    }
}
