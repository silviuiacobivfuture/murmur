//! The fonts and what egui draws by itself.

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Stroke,
    TextStyle, Theme, Vec2, epaint::text::VariationCoords, style::ScrollStyle,
};

use super::{BODY, DIALOG, GAP, Palette, RADIUS, ROUND, SMALL, TITLE, bold, medium, regular};

/// A font with many signs, which egui brings along.
pub const ALWAYS: &str = "Hack";

pub const SANS: &[u8] = include_bytes!("../../assets/AdwaitaSans-Regular.ttf");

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

/// As wide as a tip is at most. On a phone it is narrower than the window.
const TIP: f32 = 400.0;

/// Runs in each frame, since the window can change.
pub fn fit(ctx: &egui::Context) {
    let width = (ctx.content_rect().width() - 40.0).clamp(120.0, TIP);
    if (ctx.global_style().spacing.tooltip_width - width).abs() > 0.5 {
        ctx.all_styles_mut(|style| style.spacing.tooltip_width = width);
    }
}

pub fn fonts() -> FontDefinitions {
    let mut fonts = FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let mut fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    // It has lines, arrows and other signs of terminals, which agents write.
    // What the system has beyond that is asked for only when it is needed.
    fallback.push(ALWAYS.into());
    let weights = [
        ("sans", 410.0, FontFamily::Proportional),
        ("sans-medium", 570.0, FontFamily::Name("medium".into())),
        ("sans-bold", 640.0, FontFamily::Name("bold".into())),
    ];
    for (name, weight, family) in weights {
        let mut data = FontData::from_static(SANS);
        data.tweak.coords = VariationCoords::new([(b"wght", weight)]);
        fonts.font_data.insert(name.into(), Arc::new(data));
        let mut names = vec![name.to_owned()];
        names.extend(fallback.iter().cloned());
        fonts.families.insert(family, names);
    }
    // Commands and files have the same signs as other text.
    let mono = fonts.families.entry(FontFamily::Monospace).or_default();
    for name in std::iter::once("sans".to_owned()).chain(fallback) {
        if !mono.contains(&name) {
            mono.push(name);
        }
    }
    fonts
}

pub fn apply(style: &mut egui::Style, p: Palette) {
    style.text_styles = [
        (TextStyle::Heading, bold(TITLE)),
        (TextStyle::Body, regular(BODY)),
        (TextStyle::Button, medium(BODY)),
        (TextStyle::Small, regular(SMALL)),
        (TextStyle::Monospace, FontId::monospace(SMALL)),
    ]
    .into();
    style.animation_time = 0.1;
    style.interaction.selectable_labels = false;
    style.interaction.tooltip_delay = 0.4;

    let spacing = &mut style.spacing;
    spacing.item_spacing = Vec2::splat(GAP);
    spacing.button_padding = Vec2::new(12.0, 6.0);
    // Lines are as high as their text. Controls set their own height.
    spacing.interact_size.y = 21.0;
    spacing.menu_margin = Margin::same(6);
    spacing.tooltip_width = TIP;
    spacing.scroll = ScrollStyle {
        bar_width: 8.0,
        ..ScrollStyle::thin()
    };

    let visuals = &mut style.visuals;
    visuals.override_text_color = None;
    visuals.panel_fill = p.page;
    // Menus and tips float, and dialogs have a frame of their own.
    visuals.window_fill = p.raised;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(DIALOG);
    visuals.menu_corner_radius = CornerRadius::same(ROUND);
    // Only what lies above the rest has one.
    let shadow = egui::Shadow {
        offset: [0, 12],
        blur: 32,
        spread: 0,
        color: match visuals.dark_mode {
            true => Color32::from_black_alpha(115),
            false => Color32::from_rgba_unmultiplied(20, 23, 30, 41),
        },
    };
    visuals.window_shadow = shadow;
    visuals.popup_shadow = shadow;
    visuals.extreme_bg_color = p.page;
    visuals.text_edit_bg_color = Some(p.card);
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
