//! Who reaches whom: one sentence about the cause, and a table, or a list in a small window.

use eframe::egui::{CornerRadius, Frame, Label, Margin, RichText, Ui};
use murmur_proto::{LogLevel, LogLook, LookNote};

use crate::{
    app::App,
    icons, kit,
    logs::words::{self, Way},
    text,
    theme::{self, Palette, RADIUS, Tone},
};

/// A narrower column would cut the words.
const COLUMN: f32 = 130.0;

pub(super) fn show(_: &mut App, ui: &mut Ui, look: &LogLook) {
    for note in &look.notes {
        cause(ui, note);
    }
    if look.machines.len() < 2 {
        return;
    }
    ui.add_space(4.0);
    let needed = COLUMN * (look.machines.len() + 1) as f32;
    match theme::is_small(ui) || ui.available_width() < needed {
        true => list(ui, look),
        false => table(ui, look),
    }
}

fn framed(ui: &mut Ui, tone: Option<Tone>, contents: impl FnOnce(&mut Ui)) {
    let p = Palette::of(ui);
    let color = tone.map_or(p.card, |tone| p.tone(tone).gamma_multiply(0.16));
    Frame::new()
        .fill(color)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            contents(ui);
        });
}

fn cause(ui: &mut Ui, note: &LookNote) {
    let (sign, tone) = match note.level {
        LogLevel::Warning | LogLevel::Error => ((icons::WARNING, Tone::Bad), Some(Tone::Bad)),
        _ => ((icons::CHECK_CIRCLE, Tone::Good), None),
    };
    framed(ui, tone, |ui| {
        super::with_icon(ui, sign, |ui| {
            let since = match note.since {
                0 => String::new(),
                since => format!(", since {}", words::time(since, text::now())),
            };
            let title = RichText::new(format!("{}{since}", note.title));
            ui.add(Label::new(title.font(theme::medium(theme::BODY))).wrap());
            kit::note(ui, &note.text);
        });
    });
}

fn word(ui: &mut Ui, way: &Way) {
    kit::line(ui, 20.0, |ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        kit::icon(ui, way.glyph, theme::ICON_SMALL, way.tone);
        kit::text(ui, &way.word, theme::medium(theme::BODY), Some(way.tone));
    });
}

fn table(ui: &mut Ui, look: &LogLook) {
    let now = text::now();
    let count = look.machines.len() + 1;
    let title = |ui: &mut Ui, words: String| {
        kit::text(ui, words, theme::medium(theme::SMALL), Some(Tone::Plain));
    };
    ui.columns(count, |places| {
        title(&mut places[0], "From".into());
        for (ui, to) in places[1..].iter_mut().zip(&look.machines) {
            title(ui, format!("to {}", to.machine));
        }
    });
    for from in &look.machines {
        ui.columns(count, |places| {
            title(&mut places[0], from.machine.to_string());
            for (ui, to) in places[1..].iter_mut().zip(&look.machines) {
                if to.machine == from.machine {
                    kit::faint(ui, "–");
                    continue;
                }
                let way = words::way(from, &to.machine, now);
                let tone = Some(way.tone).filter(|tone| *tone != Tone::Good);
                framed(ui, tone, |ui| {
                    word(ui, &way);
                    kit::small(ui, &way.about);
                });
            }
        });
    }
}

fn list(ui: &mut Ui, look: &LogLook) {
    let now = text::now();
    for from in &look.machines {
        for to in &look.machines {
            if to.machine == from.machine {
                continue;
            }
            let way = words::way(from, &to.machine, now);
            let both = format!("{} → {}", from.machine, to.machine);
            kit::text(ui, both, theme::medium(theme::BODY), None);
            ui.horizontal_wrapped(|ui| {
                word(ui, &way);
                kit::small(ui, &way.about);
            });
            ui.separator();
        }
    }
}
