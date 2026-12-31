//! The sheet that shows what a change does before it happens. On a phone it has
//! the whole screen. No letter says yes, and Enter does what has the focus,
//! which is at first the choice that changes nothing.

use eframe::egui::{FontId, Label, RichText, ScrollArea, Ui};

use murmur_proto::Failure;

use super::{Button, Checked, controls, icon, labelled, line, note, right, text, well};
use crate::{
    herdr::look,
    icons, overlays,
    theme::{self, Palette, Tone},
};

/// One thing that changes, before and after.
pub struct Change<'a> {
    pub what: &'a str,
    /// Empty if it is not known.
    pub from: &'a str,
    pub to: &'a str,
}

/// All but the title and the word of the main button can be left out.
#[derive(Default)]
pub struct Ask<'a> {
    pub title: &'a str,
    pub changes: &'a [Change<'a>],
    /// What runs, in full.
    pub code: Option<&'a str>,
    /// The reason that was given.
    pub why: Option<&'a str>,
    /// Whether an agent could have written it.
    pub is_agent: bool,
    /// What it means in plain words, in groups with a title.
    pub effects: &'a [(&'a str, &'a [&'a str])],
    /// The exact list if `effects` says it shorter. It is shown on request.
    pub each: &'a [(&'a str, &'a [&'a str])],
    /// What stays as it is.
    pub rest: Option<&'a str>,
    /// For what cannot be undone: a text to type first, and what has that name.
    pub typed: Option<(&'a str, &'a str)>,
    /// The machine that does it, said before the yes.
    pub on: Option<&'a str>,
    pub yes: &'a str,
    pub is_danger: bool,
    /// A refusal, which is not the same as "Not now".
    pub no: Option<&'a str>,
    /// Why yes is not possible, and in words what helps, with a button for it.
    pub blocked: Option<&'a str>,
    pub help: Option<&'a str>,
    pub offer: Option<&'a str>,
    /// Why the daemon refuses it now.
    pub failure: Option<&'a Failure>,
    /// Said first, such as that something is different now.
    pub first: Option<&'a str>,
}

/// What is kept while the sheet is open.
#[derive(Default)]
pub struct Asking {
    typed: String,
    focused: bool,
    is_exact: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Answer {
    /// Nothing changes, and the question stays.
    Later,
    No,
    Yes,
    /// The button of `Ask::offer`.
    Offer,
}

impl Ask<'_> {
    /// The contents of a dialog, see `overlays::sheet`.
    pub fn show(&self, ui: &mut Ui, asking: &mut Asking) -> Option<Answer> {
        if overlays::whole_title(ui, self.title) {
            return Some(Answer::Later);
        }
        let on = if self.on.is_some() { 32.0 } else { 0.0 };
        let below = on + theme::control(ui) + 24.0;
        let offered = ScrollArea::vertical()
            .id_salt("ask")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                self.about(ui, asking)
            })
            .inner;
        if let Some(on) = self.on {
            line(ui, 20.0, |ui| {
                icon(ui, icons::DESKTOP, theme::ICON, Tone::Plain);
                let words = format!("This is done on {on}.");
                text(ui, words, theme::regular(theme::BODY), Some(Tone::Plain));
            });
        }
        self.answers(ui, asking).or(offered)
    }

    fn about(&self, ui: &mut Ui, asking: &mut Asking) -> Option<Answer> {
        if let Some(first) = self.first {
            note(ui, first);
        }
        if !self.changes.is_empty() {
            well(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                for change in self.changes {
                    change.show(ui);
                }
            });
        }
        if let Some(code) = self.code {
            command(ui, code);
        }
        if let Some(why) = self.why {
            labelled(ui, "Why", |ui| {
                let words = RichText::new(why).font(theme::regular(theme::BODY));
                ui.add(Label::new(look::lined(words)).wrap());
            });
        }
        let has_exact = !self.each.is_empty();
        let effects = match has_exact && asking.is_exact {
            true => self.each,
            false => self.effects,
        };
        for (title, lines) in effects {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                text(ui, *title, theme::medium(theme::BODY), None);
                ui.spacing_mut().item_spacing.y = 0.0;
                for words in *lines {
                    effect(ui, words);
                }
            });
        }
        if has_exact {
            let word = match asking.is_exact {
                true => "Show it in short",
                false => "Show each",
            };
            asking.is_exact ^= ui.add(Button::new(word)).clicked();
        }
        if let Some(rest) = self.rest {
            note(ui, format!("Still as before: {rest}"));
        }
        if self.is_agent {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(theme::ICON);
                    ui.add_space(2.0);
                    icon(ui, icons::WARNING, theme::ICON, Tone::Warn);
                });
                let words = "An agent could have written this reason. Say yes only if you want it yourself.";
                let color = Palette::of(ui).warn;
                let words = RichText::new(words).font(theme::regular(theme::BODY));
                ui.add(Label::new(look::lined(words.color(color))).wrap());
            });
        }
        if let Some(failure) = self.failure {
            overlays::failure_lines(ui, failure);
        }
        if let Some(help) = self.help {
            note(ui, help);
        }
        let offered = self.offer.is_some_and(|offer| {
            let button = Button::new(offer).icon(icons::LOCK);
            ui.add(button).clicked()
        });
        if let Some((name, of)) = self.typed {
            let label = format!("Type {name} to go on");
            let help =
                format!("This is the name of {of}. It keeps you from doing this by mistake.");
            Checked::new("ask", &label)
                .help(Some(&help))
                .show(ui, &mut asking.typed);
        }
        offered.then_some(Answer::Offer)
    }

    fn answers(&self, ui: &mut Ui, asking: &mut Asking) -> Option<Answer> {
        let mut answer = None;
        let missing = self
            .typed
            .filter(|(name, _)| asking.typed.trim() != *name)
            .map(|(name, _)| format!("Type {name} first"));
        controls(ui, |ui| {
            right(ui, |ui| {
                let yes = Button::new(self.yes).blocked(self.blocked.or(missing.as_deref()));
                let yes = if self.is_danger {
                    yes.danger()
                } else {
                    yes.primary()
                };
                if ui.add(yes).clicked() {
                    answer = Some(Answer::Yes);
                }
                if let Some(no) = self.no
                    && ui.add(Button::new(no)).clicked()
                {
                    answer = Some(Answer::No);
                }
                let later = ui.add(Button::new("Not now"));
                if !std::mem::replace(&mut asking.focused, true) {
                    later.request_focus();
                }
                if later.clicked() {
                    answer = Some(Answer::Later);
                }
            });
        });
        answer
    }
}

/// The whole command, and never a part: what is not seen cannot be allowed.
pub fn command(ui: &mut Ui, code: &str) {
    well(ui, |ui| {
        let words = RichText::new(code).font(FontId::monospace(theme::SMALL));
        ui.add(Label::new(words).wrap());
    });
}

impl Change<'_> {
    pub fn show(&self, ui: &mut Ui) {
        let has_before = !self.from.is_empty();
        let after = |ui: &mut Ui| {
            if has_before {
                let font = theme::regular(theme::BODY);
                text(ui, self.from, font.clone(), Some(Tone::Plain));
                text(ui, "→", font, Some(Tone::Plain));
            }
            text(ui, self.to, theme::bold(theme::BODY), None);
        };
        if theme::is_small(ui) {
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                text(ui, self.what, theme::medium(theme::BODY), None);
                line(ui, 20.0, after);
            });
            return;
        }
        line(ui, 20.0, |ui| {
            right(ui, |ui| {
                text(ui, self.to, theme::bold(theme::BODY), None);
                if has_before {
                    let font = theme::regular(theme::BODY);
                    text(ui, "→", font.clone(), Some(Tone::Plain));
                    text(ui, self.from, font, Some(Tone::Plain));
                }
                ui.with_layout(
                    eframe::egui::Layout::left_to_right(eframe::egui::Align::Center),
                    |ui| text(ui, self.what, theme::medium(theme::BODY), None),
                );
            });
        });
    }
}

fn effect(ui: &mut Ui, words: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.vertical(|ui| {
            ui.set_width(14.0);
            ui.add_space(2.0);
            text(ui, "·", theme::regular(theme::BODY), Some(Tone::Plain));
        });
        let words = RichText::new(words).font(theme::regular(theme::BODY));
        ui.add(Label::new(look::lined(words)).wrap());
    });
}
