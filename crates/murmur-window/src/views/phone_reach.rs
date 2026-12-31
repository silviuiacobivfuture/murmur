//! Whether a phone of the Human can open the page now, as this machine learns it
//! from its tailnet. A phone outside the tailnet shows only a blank page, so this
//! is said here, before it tries. The words are those of the terminal and the page.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{ReachTone, Status};

use crate::{
    icons, kit, text,
    theme::{self, Palette, Tone},
};

/// The window does not ask by itself, so what is older than this gets its age.
const OLD_MILLIS: u64 = 60_000;

/// One line for each thing, with the way out below it. Returns whether there was
/// anything to say.
pub fn show(ui: &mut Ui, status: &Status) -> bool {
    let now = text::now();
    let lines = status.reach_lines(|at| text::span(at, now));
    for line in &lines {
        let (glyph, tone) = match line.tone {
            ReachTone::Good => (icons::CHECK_CIRCLE, Tone::Good),
            ReachTone::Plain => (icons::DEVICE_MOBILE, Tone::Plain),
            ReachTone::Warn => (icons::WIFI_SLASH, Tone::Warn),
            ReachTone::Bad => (icons::X_CIRCLE, Tone::Bad),
        };
        ui.horizontal_top(|ui| {
            kit::icon(ui, glyph, theme::ICON_LIST, tone);
            ui.vertical(|ui| {
                let strong = matches!(line.tone, ReachTone::Warn | ReachTone::Bad);
                let font = match strong {
                    true => theme::medium(theme::BODY),
                    false => theme::regular(theme::BODY),
                };
                // A phone names itself, so it is shown as text.
                let color = Palette::of(ui).text;
                let said = RichText::new(text::clean(&line.text))
                    .font(font)
                    .color(color);
                ui.add(Label::new(said).wrap());
                if let Some(fix) = &line.fix {
                    kit::note(ui, text::clean(fix));
                }
                if let Some(keep) = line.keep {
                    kit::note(ui, keep);
                }
            });
        });
    }
    let at = status.reach.as_ref().map_or(now, |reach| reach.at);
    if !lines.is_empty() && now.saturating_sub(at) >= OLD_MILLIS {
        kit::faint(ui, format!("Checked {} ago", text::span(at, now)));
    }
    !lines.is_empty()
}
