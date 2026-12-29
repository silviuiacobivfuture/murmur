use eframe::egui::{
    self, Color32, CornerRadius, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, Vec2,
    Widget, WidgetInfo,
    epaint::{CornerRadiusF32, RoundedRect, tessellator::path},
    text::{LayoutJob, TextWrapping},
};

use crate::{
    herdr::look,
    theme::{self, Palette, RADIUS},
};

/// How much of the text's colour is mixed in.
pub(crate) const HOVERED: f32 = 0.09;
pub(crate) const PRESSED: f32 = 0.18;
/// The same for what is as strong as a text already: how much of it is left.
pub(crate) const INK_HOVERED: f32 = 0.86;
pub(crate) const INK_PRESSED: f32 = 0.72;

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
    /// The key that does the same, at the right end.
    key: Option<&'a str>,
    /// Why it cannot be used now.
    blocked: Option<&'a str>,
    icon_only: bool,
    small: bool,
    /// With an edge that shows on any fill.
    outlined: bool,
    /// As wide as its place.
    wide: bool,
    /// It opens a list, which an arrow at the right end tells.
    opens: bool,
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
            key: None,
            blocked: None,
            icon_only: false,
            small: false,
            outlined: false,
            wide: false,
            opens: false,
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

    pub fn outlined(mut self) -> Self {
        self.outlined = true;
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

    /// Takes the whole width then, as in the navigation.
    pub fn key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self.wide()
    }

    pub(super) fn opens(mut self) -> Self {
        self.opens = true;
        self
    }

    pub fn blocked(mut self, reason: Option<&'a str>) -> Self {
        self.blocked = reason;
        self
    }

    /// Its fill, its edge and the colour of its word.
    fn colors(&self, ui: &Ui, enabled: bool, response: &Response) -> (Color32, Color32, Color32) {
        let p = Palette::of(ui);
        let none = Color32::TRANSPARENT;
        if !enabled {
            let faded = if self.look == Look::Bare { 0.6 } else { 1.0 };
            return (none, none, p.faint.gamma_multiply(faded));
        }
        let pressed = response.is_pointer_button_down_on();
        let share = warmth(ui, response);
        match self.look {
            Look::Primary => {
                let ink = self.color.unwrap_or(p.ink);
                let word = if self.color.is_some() {
                    p.card
                } else {
                    p.on_ink
                };
                let left = match pressed {
                    true => INK_PRESSED,
                    false => 1.0 - (1.0 - INK_HOVERED) * share / HOVERED,
                };
                (p.card.lerp_to_gamma(ink, left), none, word)
            }
            // Its edge shows it on a notice, where the fill alone would vanish.
            Look::Danger if response.hovered() || pressed => {
                let share = if pressed { PRESSED } else { 0.0 };
                (p.bad.lerp_to_gamma(p.text, share), p.bad, p.on_accent)
            }
            Look::Danger => (none, p.bad, p.bad),
            Look::Plain if self.outlined => {
                (p.raised.lerp_to_gamma(p.text, share), p.border, p.text)
            }
            Look::Plain => {
                let edge = if is_on_card(ui) { p.line } else { none };
                (p.raised.lerp_to_gamma(p.text, share), edge, p.text)
            }
            Look::Bare if share > 0.0 => (p.over(share), none, p.text),
            Look::Bare => (none, none, p.soft),
        }
    }
}

/// How much something shows that the pointer is on it. A press shows at once.
pub(super) fn warmth(ui: &Ui, response: &Response) -> f32 {
    let id = response.id.with("warm");
    let warm = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), 0.08);
    match response.is_pointer_button_down_on() {
        true => PRESSED,
        false => HOVERED * warm,
    }
}

/// Whether it lies on something with a fill of its own, where a button needs an
/// edge to stand out.
fn is_on_card(ui: &Ui) -> bool {
    let p = Palette::of(ui);
    let mut fills = ui.stack().iter().map(|part| part.frame().fill);
    let nearest = fills.find(|fill| *fill != Color32::TRANSPARENT);
    nearest.is_some_and(|fill| fill != p.page && fill != p.side)
}

/// The edge of what cannot be pressed now.
fn dashed(ui: &Ui, rect: Rect) {
    let radius = if look::is_on(ui) { 0.0 } else { RADIUS.into() };
    let mut points = Vec::new();
    let edge = rect.shrink(0.5);
    path::rounded_rectangle(
        &mut points,
        RoundedRect::new(edge, CornerRadiusF32::same(radius)),
    );
    points.extend(points.first().copied());
    let stroke = Stroke::new(1.0, Palette::of(ui).line);
    ui.painter()
        .extend(Shape::dashed_line(&points, stroke, 3.0, 3.0));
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
        let height = theme::pressable(ui, if small { 28.0 } else { theme::CONTROL });
        let size = if small { theme::SMALL } else { theme::BODY };
        let font = match self.opens {
            true => theme::regular(size),
            false => theme::medium(size),
        };
        // Colours are set when painting, once it is known whether it is hovered.
        let unset = Color32::PLACEHOLDER;
        let glyph = self.glyph.map(|glyph| {
            ui.painter()
                .layout_no_wrap(glyph.into(), theme::icon(theme::ICON), unset)
        });
        let gap = match (self.key, glyph.is_some() && !self.icon_only) {
            (_, false) => 0.0,
            (Some(_), true) => 10.0,
            (None, true) => 6.0,
        };
        let padding = match (self.icon_only, small && !theme::is_small(ui)) {
            (true, _) => 6.0,
            (false, true) => 10.0,
            (false, false) => 12.0,
        };
        let key = self.key.map(|key| super::key_size(ui, key));
        let end = if self.opens {
            18.0
        } else {
            key.map_or(0.0, |size| size.x)
        };
        // It ends where its place does, however long the word is.
        let taken = glyph.as_ref().map_or(0.0, |galley| galley.size().x) + gap + 2.0 * padding;
        let label = (!self.icon_only).then(|| {
            let mut job = LayoutJob::simple_singleline(self.label.into(), font, unset);
            job.wrap = TextWrapping::truncate_at_width(ui.max_rect().width() - taken - end);
            ui.painter().layout_job(job)
        });
        let content = glyph.as_ref().map_or(0.0, |galley| galley.size().x)
            + gap
            + label.as_ref().map_or(0.0, |galley| galley.size().x);
        let least = match self.wide {
            true => ui.available_width(),
            false => height,
        };
        let width = match self.icon_only {
            true => height,
            false => (content + 2.0 * padding + end).max(least),
        };
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, height), sense);
        let name = self.name.unwrap_or(self.label);
        let role = if self.opens {
            Role::ComboBox
        } else {
            Role::Button
        };
        response.widget_info(|| WidgetInfo::labeled(role, enabled, name));

        let (fill, line, color) = self.colors(ui, enabled, &response);
        let radius = CornerRadius::same(RADIUS);
        let painter = ui.painter();
        painter.rect(
            rect,
            radius,
            fill,
            Stroke::new(1.0, line),
            StrokeKind::Inside,
        );
        if !enabled && self.look != Look::Bare {
            dashed(ui, rect);
        }
        let is_left = self.opens || self.key.is_some();
        let mut x = match is_left {
            true => rect.left() + padding,
            false => rect.center().x - content / 2.0,
        };
        for galley in [glyph, label].into_iter().flatten() {
            let size = galley.size();
            painter.galley(egui::pos2(x, rect.center().y - size.y / 2.0), galley, color);
            x += size.x + gap;
        }
        if let (Some(key), Some(size)) = (self.key, key) {
            let left = rect.right() - padding - size.x + 6.0;
            super::key_word(ui, egui::pos2(left, rect.center().y), key, p.faint);
        }
        if self.opens {
            let middle = egui::pos2(rect.right() - padding - 5.0, rect.center().y);
            let points = [(-5.0, -3.0), (5.0, -3.0), (0.0, 3.0)];
            let points = points.map(|(x, y)| middle + Vec2::new(x, y));
            let color = if enabled { p.soft } else { p.faint };
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        }
        if self.look == Look::Primary && enabled {
            // The ring must stay visible on a button that is filled.
            super::ring_around(ui, &response, RADIUS);
        } else {
            super::focus_ring(ui, &response, RADIUS);
        }
        match (self.blocked, self.tip) {
            (Some(reason), _) => response.on_hover_text(reason),
            (None, Some(tip)) => response.on_hover_text(tip),
            (None, None) => response,
        }
    }
}
