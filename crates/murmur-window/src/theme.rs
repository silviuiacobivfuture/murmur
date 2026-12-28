//! Colours, type and spacing. Everything on screen takes its look from here.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Vec2, epaint::text::VariationCoords, style::ScrollStyle,
};

pub const RADIUS: u8 = 8;
pub const GAP: f32 = 8.0;
pub const PAD: i8 = 16;
/// Height of buttons and fields where there is room. `control` gives the one to
/// use.
pub const CONTROL: f32 = 32.0;
/// Height of everything that can be pressed on a small window, as on a phone.
const TOUCH: f32 = 44.0;
/// Up to this width a window is small.
const SMALL_WINDOW: f32 = 600.0;
/// Room for a short word before what it is about, such as "Why".
pub const LABEL: f32 = 40.0;
/// The widest a column gets, so that its lines stay readable.
pub const WIDEST: f32 = 820.0;

/// Icons in badges and small lines.
pub const ICON_SMALL: f32 = 14.0;
/// Icons in controls and texts.
pub const ICON: f32 = 16.0;
/// Icons in lists.
pub const ICON_LIST: f32 = 18.0;
/// Icons at the title of a card.
pub const ICON_CARD: f32 = 20.0;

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
    /// Around what can be pressed or written in. Clearer than `line`, because
    /// it alone shows where that is.
    pub border: Color32,
    pub text: Color32,
    pub soft: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub good: Color32,
    pub warn: Color32,
    pub bad: Color32,
    pub human: Color32,
    pub agent: Color32,
    pub peer: Color32,
    pub guest: Color32,
    pub tool: Color32,
    /// Requests to move a role from one machine to another, and nothing else.
    #[allow(dead_code, reason = "for the cards of takeovers")]
    pub takeover: Color32,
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

/// Who did something. Not the same as a tone, which says how it is going. The
/// name is always written as well.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Actor {
    Human,
    /// The agent that is looked at.
    Agent,
    /// Another agent of the same Human.
    Peer,
    /// Another Human, or an agent of theirs.
    Guest,
    Subagent,
    #[allow(dead_code, reason = "for the view of an agent's work")]
    Tool,
    #[allow(dead_code, reason = "for the view of an agent's work")]
    Failed,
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
    border: rgb(0x7a8292),
    text: rgb(0xe7e9ee),
    soft: rgb(0xaab1be),
    faint: rgb(0x969dac),
    accent: rgb(0x82aaf5),
    on_accent: rgb(0x0f1420),
    good: rgb(0x7ccb97),
    warn: rgb(0xe3b767),
    bad: rgb(0xf08c93),
    human: rgb(0x82aaf5),
    agent: rgb(0x5fc9c4),
    peer: rgb(0xc3a0f5),
    guest: rgb(0xf09ac8),
    tool: rgb(0xaab1be),
    takeover: rgb(0xc5d35c),
};

const LIGHT: Palette = Palette {
    page: rgb(0xf6f7f9),
    side: rgb(0xeceef2),
    card: rgb(0xffffff),
    raised: rgb(0xeef0f4),
    selected: rgb(0xdfe8fb),
    line: rgb(0xd8dce3),
    border: rgb(0x7a828f),
    text: rgb(0x1a1e25),
    soft: rgb(0x4a5261),
    faint: rgb(0x5c6574),
    accent: rgb(0x2a5cc9),
    on_accent: rgb(0xffffff),
    good: rgb(0x1d6f42),
    warn: rgb(0x855300),
    bad: rgb(0xb0303c),
    human: rgb(0x2a5cc9),
    agent: rgb(0x0b6b68),
    peer: rgb(0x6f3fb8),
    guest: rgb(0xa32a6d),
    tool: rgb(0x4a5261),
    takeover: rgb(0x566300),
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

    pub fn actor(&self, actor: Actor) -> Color32 {
        match actor {
            Actor::Human => self.human,
            Actor::Agent | Actor::Subagent => self.agent,
            Actor::Peer => self.peer,
            Actor::Guest => self.guest,
            Actor::Tool => self.tool,
            Actor::Failed => self.bad,
        }
    }

    /// A quiet background in the colour of a tone.
    pub fn wash(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Plain => self.raised,
            _ => self.tint(self.tone(tone)),
        }
    }

    /// A quiet background in any colour.
    pub fn tint(&self, color: Color32) -> Color32 {
        self.card.lerp_to_gamma(color, 0.14)
    }
}

/// Whether the window is as small as a phone.
pub fn is_small(ui: &egui::Ui) -> bool {
    small(ui.ctx())
}

fn small(ctx: &egui::Context) -> bool {
    ctx.content_rect().width() <= SMALL_WINDOW
}

/// Height of the status line, which holds a small button.
pub fn status(ctx: &egui::Context) -> f32 {
    if small(ctx) { TOUCH } else { 30.0 }
}

/// Height of buttons, fields and the lines that hold them.
pub fn control(ui: &egui::Ui) -> f32 {
    pressable(ui, CONTROL)
}

/// Height of something else that can be pressed.
pub fn pressable(ui: &egui::Ui, height: f32) -> f32 {
    if is_small(ui) {
        height.max(TOUCH)
    } else {
        height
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
    visuals.menu_corner_radius = CornerRadius::same(10);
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
        (&mut widgets.inactive, p.raised, p.border, p.text),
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
mod contrast;
