use eframe::egui::{
    self, Color32, CornerRadius, Response, Role, Sense, Stroke, StrokeKind, Ui, Vec2, Widget,
    WidgetInfo,
    text::{LayoutJob, TextWrapping},
};

use crate::theme::{self, Palette, RADIUS};

/// How much of the text's colour is mixed in.
pub(crate) const HOVERED: f32 = 0.08;
pub(crate) const PRESSED: f32 = 0.16;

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
    small: bool,
    /// As wide as its place.
    wide: bool,
    /// Instead of the usual one of a main action.
    color: Option<Color32>,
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
            small: false,
            wide: false,
            color: None,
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

    /// A main action in the colour of what it is about.
    pub fn primary_in(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self.primary()
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub fn bare(mut self) -> Self {
        self.look = Look::Bare;
        self
    }

    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// Shows only the icon. The word stays as its name and tooltip.
    pub fn icon_only(mut self) -> Self {
        self.icon_only = true;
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
    icon_button_if(ui, glyph, name, None)
}

/// The same, with the reason if it cannot be used now.
pub fn icon_button_if(ui: &mut Ui, glyph: &str, name: &str, blocked: Option<&str>) -> Response {
    let button = Button::new(name).icon(glyph).bare().tip(name);
    ui.add(button.icon_only().blocked(blocked))
}

impl Widget for Button<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        let enabled = self.blocked.is_none() && ui.is_enabled();
        let small = self.small;
        let height = theme::pressable(ui, if small { 26.0 } else { theme::CONTROL });
        let font = theme::medium(if small { theme::SMALL } else { theme::BODY });
        // Colours are set when painting, once it is known whether it is hovered.
        let unset = Color32::PLACEHOLDER;
        let glyph = self.glyph.map(|glyph| {
            ui.painter()
                .layout_no_wrap(glyph.into(), theme::icon(theme::ICON), unset)
        });
        let gap = if glyph.is_some() && !self.icon_only {
            7.0
        } else {
            0.0
        };
        let padding = match (self.icon_only, small) {
            (true, _) => 8.0,
            (false, true) => 9.0,
            (false, false) => 13.0,
        };
        // It ends where its place does, however long the word is.
        let taken = glyph.as_ref().map_or(0.0, |galley| galley.size().x) + gap + 2.0 * padding;
        let label = (!self.icon_only).then(|| {
            let mut job = LayoutJob::simple_singleline(self.label.into(), font, unset);
            job.wrap = TextWrapping::truncate_at_width(ui.max_rect().width() - taken);
            ui.painter().layout_job(job)
        });
        let content = glyph.as_ref().map_or(0.0, |galley| galley.size().x)
            + gap
            + label.as_ref().map_or(0.0, |galley| galley.size().x);
        let least = if self.wide {
            ui.available_width()
        } else {
            height
        };
        let width = (content + 2.0 * padding).max(least);
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        let name = self.name.unwrap_or(self.label);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, name));

        let hovered = enabled && response.hovered();
        let pressed = enabled && response.is_pointer_button_down_on();
        let (mut fill, mut line, mut color) = match self.look {
            Look::Primary => (
                self.color.unwrap_or(p.accent),
                Color32::TRANSPARENT,
                p.on_accent,
            ),
            // Its edge shows it on a notice, where the fill alone would vanish.
            Look::Danger => (p.wash(theme::Tone::Bad), p.bad, p.bad),
            Look::Plain => (p.raised, p.border, p.text),
            Look::Bare => (Color32::TRANSPARENT, Color32::TRANSPARENT, p.soft),
        };
        if !enabled {
            if self.look != Look::Bare {
                (fill, line) = (p.raised, p.line);
            }
            color = p.faint;
        } else if hovered || pressed {
            if self.look == Look::Danger {
                (fill, color) = (p.bad, p.on_accent);
            }
            fill = match (self.look, pressed) {
                (Look::Bare, _) => p.raised,
                (Look::Danger, false) => fill,
                _ => fill.lerp_to_gamma(p.text, if pressed { PRESSED } else { HOVERED }),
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
