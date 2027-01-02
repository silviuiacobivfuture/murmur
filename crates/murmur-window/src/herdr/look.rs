//! The look of the layout herdr: letters of one width, thin lines, no round
//! corners and few colours.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, Context, FontData, FontDefinitions, FontFamily, FontId, Id, Shape, Stroke,
    Style, Theme, Ui, Visuals,
};

use crate::theme::{self, Palette};

pub const LINE: f32 = 20.0;
/// Below this width a pane leaves out what matters least.
pub const NARROW: f32 = 420.0;

const fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const DARK: Palette = Palette {
    page: rgb(0x1e1f24),
    side: rgb(0x1e1f24),
    card: rgb(0x1e1f24),
    raised: rgb(0x2f3138),
    selected: rgb(0x2b2f3b),
    line: rgb(0x3a3c45),
    border: rgb(0x6f7482),
    text: rgb(0xc3c8d4),
    soft: rgb(0xa9afbd),
    faint: rgb(0x989dac),
    accent: rgb(0x7aa8e6),
    on_accent: rgb(0x14161c),
    ink: rgb(0x7aa8e6),
    on_ink: rgb(0x14161c),
    good: rgb(0x98c379),
    warn: rgb(0xe5c07b),
    bad: rgb(0xef7f88),
    human: rgb(0x7aa8e6),
    agent: rgb(0xc3c8d4),
    guest: rgb(0xf09ac8),
    lead: rgb(0xf7ec5a),
    shared: rgb(0xc4a5f7),
    agents: crate::theme::AGENTS_DARK,
    tool: rgb(0xa9afbd),
};

const LIGHT: Palette = Palette {
    page: rgb(0xf4f5f8),
    side: rgb(0xf4f5f8),
    card: rgb(0xf4f5f8),
    raised: rgb(0xe2e4ea),
    selected: rgb(0xdbe4f8),
    line: rgb(0xcfd2db),
    border: rgb(0x757a8a),
    text: rgb(0x30333f),
    soft: rgb(0x4b4f5e),
    faint: rgb(0x595e6e),
    accent: rgb(0x2459c4),
    on_accent: rgb(0xffffff),
    ink: rgb(0x2459c4),
    on_ink: rgb(0xffffff),
    good: rgb(0x2c6b22),
    warn: rgb(0x7d5200),
    bad: rgb(0xb0223c),
    human: rgb(0x2459c4),
    agent: rgb(0x30333f),
    guest: rgb(0xa32a6d),
    lead: rgb(0x504600),
    shared: rgb(0x6b2fc0),
    agents: crate::theme::AGENTS_LIGHT,
    tool: rgb(0x4b4f5e),
};

/// The colours that only this layout has.
pub struct Extra {
    pub teal: Color32,
    pub purple: Color32,
    /// Behind what the Human wrote.
    pub band: Color32,
}

const EXTRA_DARK: Extra = Extra {
    teal: rgb(0x7fc8c0),
    purple: rgb(0xc08be0),
    band: rgb(0x2f3036),
};
const EXTRA_LIGHT: Extra = Extra {
    teal: rgb(0x0b6660),
    purple: rgb(0x7436b0),
    band: rgb(0xe4e6ec),
};

/// The palette of this layout, if what is drawn has it. Its own page colour
/// tells, so that nothing else has to know which layout is open.
pub fn palette(visuals: &Visuals) -> Option<Palette> {
    let own = pick(visuals.dark_mode);
    (visuals.panel_fill == own.page).then_some(own)
}

fn pick(is_dark: bool) -> Palette {
    if is_dark { DARK } else { LIGHT }
}

pub fn extra(ui: &Ui) -> Extra {
    match ui.visuals().dark_mode {
        true => EXTRA_DARK,
        false => EXTRA_LIGHT,
    }
}

pub fn is_on(ui: &Ui) -> bool {
    palette(ui.visuals()).is_some()
}

/// The edge of a dialog.
pub fn edge(ui: &Ui) -> Color32 {
    let p = Palette::of(ui);
    if is_on(ui) { p.accent } else { p.line }
}

/// A line across the current width.
pub fn divider(ui: &mut Ui) {
    let line = Palette::of(ui).line;
    let size = egui::vec2(ui.available_width(), 1.0);
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    ui.painter().rect_filled(rect, 0.0, line);
}

/// The height of a line that can be opened.
pub fn fold_height(ui: &Ui) -> f32 {
    theme::pressable(ui, if is_on(ui) { LINE } else { 32.0 })
}

/// Text of several lines, as far apart as in a terminal. The other layout has
/// the same height for its own letters.
pub fn lined(text: egui::RichText) -> egui::RichText {
    text.line_height(Some(LINE))
}

/// How far apart the parts of an agent's work are.
pub fn between(ui: &Ui, usual: f32) -> f32 {
    if is_on(ui) { 10.0 } else { usual }
}

/// Leaves out what this machine has, so that a test sees what is on one without
/// any fonts.
#[doc(hidden)]
pub fn use_own_fonts_only(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(own_only(), true));
}

fn own_only() -> Id {
    Id::unique("own fonts only")
}

pub fn install(ctx: &Context) {
    let own_only: Option<bool> = ctx.data(|data| data.get_temp(own_only()));
    ctx.set_fonts(match own_only {
        Some(true) => fonts(|_| None),
        _ => fonts(|path| std::fs::read(path).ok()),
    });
    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |style| apply(style, pick(theme == Theme::Dark)));
    }
}

fn apply(style: &mut Style, p: Palette) {
    theme::apply(style, p);
    let visuals = &mut style.visuals;
    visuals.window_fill = p.card;
    visuals.window_stroke = Stroke::new(1.0, p.accent);
    visuals.menu_corner_radius = 0.into();
    visuals.window_corner_radius = 0.into();
    visuals.window_shadow = egui::Shadow::NONE;
    visuals.popup_shadow = egui::Shadow::NONE;
}

/// Where systems keep letters of one width: the usual ones, the bold ones, and
/// their places in the file. The first that is there counts.
const SYSTEM: [(&str, &str, [u32; 2]); 6] = [
    (
        "/usr/share/fonts/Adwaita/AdwaitaMono-Regular.ttf",
        "/usr/share/fonts/Adwaita/AdwaitaMono-Bold.ttf",
        [0, 0],
    ),
    (
        "/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf",
        "/usr/share/fonts/TTF/JetBrainsMono-Bold.ttf",
        [0, 0],
    ),
    (
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
        [0, 0],
    ),
    (
        "/usr/share/fonts/TTF/DejaVuSansMono.ttf",
        "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
        [0, 0],
    ),
    (
        "/System/Library/Fonts/Menlo.ttc",
        "/System/Library/Fonts/Menlo.ttc",
        [0, 1],
    ),
    (
        "C:\\Windows\\Fonts\\consola.ttf",
        "C:\\Windows\\Fonts\\consolab.ttf",
        [0, 0],
    ),
];

/// Letters of one width look larger than others of the same size.
const SCALE: f32 = 13.5 / theme::BODY;

/// egui stops the program on a file that is no font.
fn font(bytes: Vec<u8>, index: u32) -> Option<FontData> {
    let is_font = [&[0, 1, 0, 0][..], b"true", b"OTTO", b"ttcf"]
        .iter()
        .any(|start| bytes.starts_with(start));
    let mut font = FontData::from_owned(bytes);
    font.index = index;
    font.tweak.scale = SCALE;
    is_font.then_some(font)
}

/// All text in letters of one width. Without any on this machine, egui's own.
fn fonts(read: impl Fn(&str) -> Option<Vec<u8>>) -> FontDefinitions {
    let mut fonts = theme::fonts();
    let found = SYSTEM.iter().find_map(|(usual, bold, [first, second])| {
        Some((font(read(usual)?, *first)?, font(read(bold)?, *second)?))
    });
    let names = match found {
        Some((usual, bold)) => {
            for (name, data) in [("mono", usual), ("mono-bold", bold)] {
                fonts.font_data.insert(name.into(), Arc::new(data));
            }
            ["mono", "mono-bold"]
        }
        None => [theme::ALWAYS; 2],
    };
    let families = [
        (FontFamily::Proportional, names[0]),
        (FontFamily::Monospace, names[0]),
        (FontFamily::Name("medium".into()), names[1]),
        (FontFamily::Name("bold".into()), names[1]),
    ];
    for (family, name) in families {
        let family = fonts.families.entry(family).or_default();
        family.retain(|known| known != name && !known.starts_with("sans"));
        family.insert(0, name.into());
        // A font of the system may lack signs that are drawn here.
        for last in [theme::ALWAYS, "sans"] {
            if !family.iter().any(|known| known == last) {
                family.push(last.into());
            }
        }
    }
    fonts
}

pub fn regular() -> FontId {
    theme::regular(theme::BODY)
}

pub fn bold() -> FontId {
    theme::bold(theme::BODY)
}

/// The width of a letter.
pub fn ch(ui: &Ui) -> f32 {
    ui.fonts_mut(|fonts| fonts.glyph_width(&regular(), '0'))
}

/// Takes the round corners from everything that was drawn in this frame, so
/// that the cards and controls of the other layout fit in.
pub fn square(ctx: &Context) {
    let layers: Vec<_> = ctx.memory(|memory| memory.layer_ids().collect());
    let background = egui::LayerId::background();
    ctx.graphics_mut(|graphics| {
        for layer in layers.into_iter().chain([background]) {
            let Some(list) = graphics.get_mut(layer) else {
                continue;
            };
            for index in 0..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(index), |shape| {
                    flatten(&mut shape.shape);
                });
            }
        }
    });
}

fn flatten(shape: &mut Shape) {
    match shape {
        Shape::Rect(rect) => rect.corner_radius = 0.into(),
        Shape::Vec(all) => all.iter_mut().for_each(flatten),
        _ => {}
    }
}
