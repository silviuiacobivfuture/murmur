//! Colours, type and spacing. Everything on screen takes its look from here.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Vec2, epaint::text::VariationCoords, style::ScrollStyle,
};

pub const RADIUS: u8 = 8;
pub const GAP: f32 = 8.0;
pub const PAD: i8 = 16;
/// Height of buttons and fields.
pub const CONTROL: f32 = 32.0;

const SANS: &[u8] = include_bytes!("../assets/AdwaitaSans-Regular.ttf");

/// Text sizes. Four are enough for a clear hierarchy.
pub const TITLE: f32 = 19.0;
pub const HEADING: f32 = 14.5;
pub const BODY: f32 = 13.5;
pub const SMALL: f32 = 12.0;

#[derive(Clone, Copy)]
pub struct Palette {
    pub page: Color32,
    pub side: Color32,
    pub card: Color32,
    pub raised: Color32,
    pub selected: Color32,
    pub line: Color32,
    pub text: Color32,
    pub soft: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
}

/// What a colour means. The meaning is always also given as an icon or a word.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Plain,
    Accent,
    Good,
    Warn,
    Bad,
}

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const DARK: Palette = Palette {
    page: rgb(0x15171c),
    side: rgb(0x101216),
    card: rgb(0x1c1f26),
    raised: rgb(0x262a33),
    selected: rgb(0x263247),
    line: rgb(0x2b303a),
    text: rgb(0xe7e9ee),
    soft: rgb(0xaab1be),
    faint: rgb(0x9299a8),
    accent: rgb(0x82aaf5),
    on_accent: rgb(0x0f1420),
    good: rgb(0x7ccb97),
    warn: rgb(0xe3b767),
    bad: rgb(0xf08c93),
};

const LIGHT: Palette = Palette {
    page: rgb(0xf6f7f9),
    side: rgb(0xeceef2),
    card: rgb(0xffffff),
    raised: rgb(0xeef0f4),
    selected: rgb(0xdfe8fb),
    line: rgb(0xd8dce3),
    text: rgb(0x1a1e25),
    soft: rgb(0x4a5261),
    faint: rgb(0x5c6574),
    accent: rgb(0x2a5cc9),
    on_accent: rgb(0xffffff),
    good: rgb(0x1d6f42),
    warn: rgb(0x855300),
    bad: rgb(0xb0303c),
};

impl Palette {
    pub fn of(ui: &egui::Ui) -> Self {
        Self::pick(ui.visuals().dark_mode)
    }

    fn pick(dark: bool) -> Self {
        if dark { DARK } else { LIGHT }
    }

    pub fn tone(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.soft,
            Tone::Accent => self.accent,
            Tone::Good => self.good,
            Tone::Warn => self.warn,
            Tone::Bad => self.bad,
        }
    }

    /// A quiet background in the colour of a tone.
    pub fn wash(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.raised,
            _ => self.card.lerp_to_gamma(self.tone(tone), 0.14),
        }
    }
}

pub fn regular(size: f32) -> FontId {
    FontId::proportional(size)
}

pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("medium".into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn icon(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("phosphor".into()))
}

/// Applies the fonts and both themes to a context.
pub fn install(ctx: &egui::Context) {
    ctx.set_fonts(fonts());
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| {
            apply(style, Palette::pick(theme == Theme::Dark))
        });
    }
    ctx.options_mut(|options| {
        // Zooming stays available through Ctrl with plus and minus.
        options.zoom_with_keyboard = true;
    });
}

fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let weights = [
        ("sans", 410.0, FontFamily::Proportional),
        ("sans-medium", 520.0, FontFamily::Name("medium".into())),
        ("sans-bold", 630.0, FontFamily::Name("bold".into())),
    ];
    for (name, weight, family) in weights {
        let mut data = FontData::from_static(SANS);
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.into(), Arc::new(data));
        let mut names = vec![name.to_owned()];
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    }
    fonts
}

fn apply(style: &mut egui::Style, p: Palette) {
    style.text_styles = [
        (TextStyle::Heading, bold(TITLE)),
        (TextStyle::Body, regular(BODY)),
        (TextStyle::Button, medium(BODY)),
        (TextStyle::Small, regular(SMALL)),
        (TextStyle::Monospace, FontId::monospace(12.5)),
    ]
    .into();
    style.animation_time = 0.1;
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.4;

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::splat(GAP);
    spacing.button_padding = Vec2::new(12.0, 6.0);
    // Lines are as high as their text. Controls set their own height.
    spacing.interact_size.y = 20.0;
    spacing.menu_margin = Margin::same(6);
    spacing.tooltip_width = 420.0;
    spacing.scroll = ScrollStyle {
        bar_width: 8.0,
        ..ScrollStyle::thin()
    };

    let visuals = &mut style.visuals;
    visuals.override_text_color = None;
    visuals.panel_fill = p.page;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0, p.line);
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS);
    visuals.extreme_bg_color = p.page;
    visuals.text_edit_bg_color = Some(p.page);
    visuals.faint_bg_color = p.raised;
    visuals.hyperlink_color = p.accent;
    visuals.weak_text_color = Some(p.faint);
    visuals.warn_fg_color = p.warn;
    visuals.error_fg_color = p.bad;
    visuals.selection.bg_fill = p.accent.gamma_multiply(0.35);
    visuals.selection.stroke = Stroke::new(1.5, p.accent);
    // A blinking cursor would repaint the window forever.
    visuals.text_cursor.blink = false;
    visuals.text_cursor.stroke = Stroke::new(1.5, p.accent);

    let widgets = &mut visuals.widgets;
    for (state, fill, line, text) in [
        (&mut widgets.noninteractive, p.card, p.line, p.text),
        (&mut widgets.inactive, p.raised, p.line, p.text),
        (&mut widgets.hovered, p.raised, p.faint, p.text),
        (&mut widgets.active, p.selected, p.accent, p.text),
        (&mut widgets.open, p.raised, p.accent, p.text),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0, line);
        state.fg_stroke = Stroke::new(1.0, text);
        state.corner_radius = CornerRadius::same(RADIUS);
        state.expansion = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Color32) -> f32 {
        let [r, g, b, _] = egui::Rgba::from(color).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    fn contrast(a: Color32, b: Color32) -> f32 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn all_text_is_readable_on_every_background() {
        for p in [DARK, LIGHT] {
            for background in [p.page, p.side, p.card, p.raised, p.selected] {
                for text in [p.text, p.soft, p.faint, p.accent, p.good, p.warn, p.bad] {
                    let ratio = contrast(text, background);
                    assert!(ratio >= 4.5, "{text:?} on {background:?}: {ratio}");
                }
            }
            for tone in [Tone::Accent, Tone::Good, Tone::Warn, Tone::Bad] {
                assert!(contrast(p.tone(tone), p.wash(tone)) >= 4.5, "{tone:?}");
            }
            assert!(contrast(p.on_accent, p.accent) >= 4.5);
        }
    }
}
