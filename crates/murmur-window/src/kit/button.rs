use eframe::egui::{
    self, Align, Color32, CornerRadius, Direction, Rect, Response, Role, Sense, Shape, Stroke, Ui,
    Vec2, Widget, WidgetInfo,
    text::{LayoutJob, TextWrapping},
};

use crate::theme::{self, Palette, RADIUS};

/// How much of the tone of a press the pointer alone shows.
const HOVERED: f32 = 0.65;
/// How much is left of the ink of a main action.
pub(crate) const INK_HOVERED: f32 = 0.88;
pub(crate) const INK_PRESSED: f32 = 0.76;
/// Beside a word. It hangs over the edge by that, so that the word begins where
/// the text above it does.
pub(super) const HANGS: f32 = 8.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Look {
    Plain,
    Primary,
    Danger,
}

/// A button that explains itself: an icon, a word, its shortcut, and the reason
/// when it cannot be used. It is a word in the accent, unless it is the main
/// action of a view, which is filled.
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
    round: bool,
    small: bool,
    /// What it does can do harm.
    grave: bool,
    /// As wide as its place.
    wide: bool,
    /// It opens a list, which an arrow at the right end tells.
    opens: bool,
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
            round: false,
            small: false,
            grave: false,
            wide: false,
            opens: false,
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

    /// A main action that can do harm, in red.
    pub fn grave(mut self) -> Self {
        self.grave = true;
        self
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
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

    /// Only the icon, in a circle.
    pub fn round(mut self) -> Self {
        self.round = true;
        self.icon_only()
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

    pub fn opens(mut self) -> Self {
        self.opens = true;
        self
    }

    pub fn blocked(mut self, reason: Option<&'a str>) -> Self {
        self.blocked = reason;
        self
    }

    /// Its fill and the colour of its word.
    fn colors(&self, ui: &Ui, enabled: bool, response: &Response) -> (Color32, Color32) {
        let p = Palette::of(ui);
        let none = Color32::TRANSPARENT;
        if !enabled {
            let fill = match self.look {
                Look::Primary => raised(ui),
                _ => none,
            };
            return (fill, p.faint);
        }
        let share = warmth(ui, response);
        if self.look == Look::Primary {
            let left = match response.is_pointer_button_down_on() {
                true => INK_PRESSED,
                false => 1.0 - (1.0 - INK_HOVERED) * share,
            };
            let (ink, word) = match self.grave {
                true => (p.bad, p.page),
                false => (p.ink, p.on_ink),
            };
            return (p.page.lerp_to_gamma(ink, left), word);
        }
        let color = match self.look {
            Look::Danger => p.bad,
            _ if self.icon_only || self.key.is_some() => p.soft,
            _ => p.accent,
        };
        (raised(ui).gamma_multiply(share), color)
    }
}

/// The tone of what is pressed, which must be seen on what is raised already.
pub(super) fn raised(ui: &Ui) -> Color32 {
    let p = Palette::of(ui);
    match super::fill_below(ui) == p.raised {
        true => p.selected,
        false => p.raised,
    }
}

/// How much something shows that the pointer is on it, up to 1. A press shows
/// at once.
pub(crate) fn warmth(ui: &Ui, response: &Response) -> f32 {
    let id = response.id.with("warm");
    let warm = ui
        .ctx()
        .animate_bool_with_time(id, response.hovered(), 0.08);
    match response.is_pointer_button_down_on() {
        true => 1.0,
        false => HOVERED * warm,
    }
}

/// A button without a visible word. The name is its tip.
pub fn icon_button(ui: &mut Ui, glyph: &str, name: &str) -> Response {
    icon_button_if(ui, glyph, name, None)
}

/// The same, with the reason if it cannot be used now.
pub fn icon_button_if(ui: &mut Ui, glyph: &str, name: &str, blocked: Option<&str>) -> Response {
    let button = Button::new(name).icon(glyph).tip(name);
    ui.add(button.icon_only().blocked(blocked))
}

impl Widget for Button<'_> {
    fn ui(mut self, ui: &mut Ui) -> Response {
        let p = Palette::of(ui);
        if self.look == Look::Primary && super::is_later(ui) {
            self.look = Look::Plain;
        }
        let enabled = self.blocked.is_none() && ui.is_enabled();
        let small = self.small;
        let least = if small { 32.0 } else { theme::CONTROL };
        let is_touched = theme::is_small(ui);
        let height = match is_touched && self.look == Look::Primary && !self.icon_only {
            true => MAIN,
            false => theme::pressable(ui, least),
        };
        let size = match small && !is_touched {
            true => theme::SMALL,
            false => theme::BODY,
        };
        // Colours are set when painting, once it is known whether it is hovered.
        let unset = Color32::PLACEHOLDER;
        let is_filled = self.look == Look::Primary;
        let icon = match (self.icon_only, small) {
            (true, false) => theme::ICON_LIST,
            _ => theme::ICON,
        };
        let glyph = self.glyph.map(|glyph| {
            ui.painter()
                .layout_no_wrap(glyph.into(), theme::icon(icon), unset)
        });
        let gap = match (self.key, glyph.is_some() && !self.icon_only) {
            (_, false) => 0.0,
            (Some(_), true) => 12.0,
            (None, true) => 6.0,
        };
        let padding = match is_filled && !self.icon_only {
            true => 16.0,
            false => HANGS,
        };
        let key = self.key.map(|key| super::key_size(ui, key));
        let end = match self.opens {
            true => ARROW + 6.0,
            false => key.map_or(0.0, |size| size.x),
        };
        // It ends where its place does, however long the word is.
        let taken = glyph.as_ref().map_or(0.0, |galley| galley.size().x) + gap + 2.0 * padding;
        let label = (!self.icon_only).then(|| {
            let font = theme::medium(size);
            let mut job = LayoutJob::simple_singleline(self.label.into(), font, unset);
            job.wrap = TextWrapping::truncate_at_width(ui.max_rect().width() - taken - end);
            ui.painter().layout_job(job)
        });
        let content = glyph.as_ref().map_or(0.0, |galley| galley.size().x)
            + gap
            + label.as_ref().map_or(0.0, |galley| galley.size().x);
        let width = match (self.icon_only, self.wide) {
            (true, _) => height,
            (false, true) => ui.available_width(),
            (false, false) => content + 2.0 * padding + end,
        };
        // Then a tip can say why, for the keyboard too.
        let sense = match enabled {
            true => Sense::click(),
            false => Sense::focusable_noninteractive(),
        };
        let over = if is_filled || self.wide { 0.0 } else { HANGS };
        let (rect, response) = hanging(ui, Vec2::new(width, height), over, sense);
        let name = self.name.unwrap_or(self.label);
        let role = if self.opens {
            Role::ComboBox
        } else {
            Role::Button
        };
        response.widget_info(|| WidgetInfo::labeled(role, enabled, name));

        let (fill, color) = self.colors(ui, enabled, &response);
        let painter = ui.painter();
        let radius = match self.round {
            true => (height / 2.0) as u8,
            false => RADIUS,
        };
        painter.rect_filled(rect, CornerRadius::same(radius), fill);
        let mut x = match self.key {
            Some(_) => rect.left() + padding,
            None => rect.center().x - (content + end) / 2.0,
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
            let middle = egui::pos2(x - gap + 6.0 + ARROW / 2.0, rect.center().y);
            let points = [(-0.5, -3.0), (0.5, -3.0), (0.0, 3.0)];
            let points = points.map(|(x, y)| middle + Vec2::new(x * ARROW, y));
            painter.add(Shape::convex_polygon(points.to_vec(), color, Stroke::NONE));
        }
        super::ring_around(ui, &response, radius);
        match self.blocked.or(self.tip) {
            // The command key of a Mac has another name.
            Some(text) if cfg!(target_os = "macos") => {
                super::tip(response, &text.replace("Ctrl+", "Cmd+"))
            }
            Some(text) => super::tip(response, text),
            None => response,
        }
    }
}

/// The height of the main button on a phone.
const MAIN: f32 = 48.0;

/// How wide the arrow of a button is that opens a list.
const ARROW: f32 = 10.0;

/// A place in the line. If it is the first one there, it begins `over` before the
/// edge, or ends that much after it where the line is laid out from the right.
fn hanging(ui: &mut Ui, size: Vec2, over: f32, sense: Sense) -> (Rect, Response) {
    let (place, free) = (ui.max_rect(), ui.available_rect_before_wrap());
    let layout = ui.layout();
    let is_first = |a: f32, b: f32| over > 0.0 && (a - b).abs() < 0.5;
    let by = match (layout.main_dir(), layout.horizontal_align()) {
        (Direction::RightToLeft, _) if is_first(free.right(), place.right()) => over,
        (Direction::LeftToRight, _) if is_first(free.left(), place.left()) => -over,
        (Direction::TopDown, Align::Min) => -over,
        _ => 0.0,
    };
    let (id, rect) = ui.allocate_space(size - Vec2::new(by.abs(), 0.0));
    let rect = match by < 0.0 {
        true => rect.with_min_x(rect.left() + by),
        false => rect.with_max_x(rect.right() + by),
    };
    (rect, ui.interact(rect, id, sense))
}
