//! Machines with different versions: one entry for all, in a colour that neither
//! approvals nor problems have, with an icon and words.

use eframe::egui::{Align, Color32, Label, Layout, RichText, Sense, Ui, vec2};
use murmur_proto::Failure;

use super::{
    Button, badge, controls, faint, guest_badge, heading, icon_in, indented, machine_icon, note,
    notice, progress, right, text,
};
use crate::{
    icons, overlays,
    theme::{self, Palette, Tone},
};

/// How far the update of a machine is.
pub enum Updating<'a> {
    /// It does it when it is back.
    Later,
    Running {
        /// `None` if that is not known.
        share: Option<f32>,
        said: &'a str,
    },
    /// With its way out.
    Failed(&'a Failure),
    /// Its Human was asked.
    Asked,
}

pub struct Versioned<'a> {
    pub name: &'a str,
    pub is_this: bool,
    /// The other Human whose machine it is.
    pub human: Option<&'a str>,
    pub version: &'a str,
    /// For how long it is away. `None` if it is online.
    pub away: Option<&'a str>,
    /// What waits for it, such as "2 messages wait".
    pub waits: Option<&'a str>,
    pub update: Option<Updating<'a>>,
}

/// What was chosen, with the place of the machine in the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Chosen {
    All,
    Later,
    One(usize),
    /// To ask the Human of that machine.
    Ask(usize),
}

pub fn versions(
    ui: &mut Ui,
    machines: &[Versioned<'_>],
    newest: &str,
    blocked: Option<&str>,
) -> Option<Chosen> {
    let p = Palette::of(ui);
    let mut chosen = None;
    notice(ui, p.update, |ui| {
        ui.horizontal(|ui| {
            icon_in(ui, icons::ARROWS_CLOCKWISE, theme::ICON_CARD, p.update);
            heading(ui, "Different versions");
        });
        note(
            ui,
            format!("The newest is {newest}. Some things wait until every machine has it."),
        );
        for (index, machine) in machines.iter().enumerate() {
            divider(ui);
            chosen = chosen.or(machine.show(ui, index, newest, blocked));
        }
        ui.add_space(4.0);
        let is_open = machines.iter().any(|machine| machine.is_open(newest));
        let none = (!is_open).then_some("Nothing is left to update from here");
        controls(ui, |ui| {
            right(ui, |ui| {
                let all = format!("Update all to {newest}");
                let all = Button::new(&all).primary().icon(icons::DOWNLOAD_SIMPLE);
                if ui.add(all.blocked(blocked.or(none))).clicked() {
                    chosen = Some(Chosen::All);
                }
                if ui.add(Button::new("Not now").outlined()).clicked() {
                    chosen = Some(Chosen::Later);
                }
            });
        });
    });
    chosen
}

/// The usual line would vanish on this fill.
fn divider(ui: &mut Ui) {
    let p = Palette::of(ui);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, 0.0, p.card.lerp_to_gamma(p.update, 0.22));
}

impl Versioned<'_> {
    /// Whether "Update all" does something for it.
    fn is_open(&self, newest: &str) -> bool {
        self.version != newest
            && self.human.is_none()
            && matches!(self.update, None | Some(Updating::Failed(_)))
    }

    fn show(
        &self,
        ui: &mut Ui,
        index: usize,
        newest: &str,
        blocked: Option<&str>,
    ) -> Option<Chosen> {
        let state = match (self.is_this, self.away) {
            (true, Some(away)) => format!("This machine · Away for {away}"),
            (true, None) => "This machine · Online".into(),
            (false, Some(away)) => format!("Away for {away}"),
            (false, None) => "Online".into(),
        };
        let mut chosen = None;
        let mut is_below = false;
        controls(ui, |ui| {
            right(ui, |ui| {
                chosen = self.end(ui, index, newest, blocked);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let icon = machine_icon(self.is_this);
                    icon_in(ui, icon, theme::ICON_LIST, Palette::of(ui).soft);
                    text(ui, self.name, theme::bold(theme::BODY), None);
                    text(
                        ui,
                        self.version,
                        theme::regular(theme::BODY),
                        Some(Tone::Plain),
                    );
                    if let Some(human) = self.human {
                        guest_badge(ui, human);
                    }
                    let font = theme::regular(theme::SMALL);
                    let unset = Color32::PLACEHOLDER;
                    let needed = ui.painter().layout_no_wrap(state.clone(), font, unset);
                    is_below = needed.size().x > ui.available_width();
                    if !is_below {
                        faint(ui, &state);
                    }
                });
            });
        });
        indented(ui, theme::ICON_LIST + 8.0, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if is_below {
                faint(ui, &state);
            }
            self.about(ui, newest);
        });
        chosen
    }

    fn about(&self, ui: &mut Ui, newest: &str) {
        let small = theme::regular(theme::SMALL);
        if let Some(waits) = self.waits {
            let words = format!("{waits} until {} has {newest}", self.name);
            text(ui, words, small.clone(), Some(Tone::Plain));
        }
        match &self.update {
            Some(Updating::Running { share, said }) => {
                ui.add(Label::new(RichText::new(*said).font(small)).wrap());
                if let Some(share) = share {
                    progress(ui, *share, Tone::Accent);
                }
                ui.add_space(4.0);
            }
            Some(Updating::Failed(failure)) => {
                overlays::failure_lines(ui, failure);
                ui.add_space(4.0);
            }
            _ => {}
        }
    }

    fn end(
        &self,
        ui: &mut Ui,
        index: usize,
        newest: &str,
        blocked: Option<&str>,
    ) -> Option<Chosen> {
        if self.version == newest {
            badge(ui, icons::CHECK, "Newest", Tone::Good);
            return None;
        }
        let quiet = |ui: &mut Ui, glyph, words: &str| {
            badge(ui, glyph, words, Tone::Plain);
            None
        };
        let human = self.human.unwrap_or_default();
        let press = |ui: &mut Ui, word: &str, name: &str, chosen| {
            let button = Button::new(word).small().outlined().named(name);
            let pressed = ui.add(button.blocked(blocked)).clicked();
            pressed.then_some(chosen)
        };
        match (&self.update, self.human) {
            (Some(Updating::Running { .. }), _) => quiet(ui, icons::HOURGLASS, "Updating"),
            (Some(Updating::Later), _) => quiet(ui, icons::CLOCK, "When it is back"),
            (Some(Updating::Asked), _) => quiet(ui, icons::CLOCK, &format!("{human} was asked")),
            (_, Some(human)) => {
                let word = format!("Ask {human} to update");
                let name = format!("{word} {}", self.name);
                press(ui, &word, &name, Chosen::Ask(index))
            }
            (Some(Updating::Failed(_)), None) => {
                let name = format!("Try again to update {}", self.name);
                press(ui, "Try again", &name, Chosen::One(index))
            }
            (None, None) => {
                let name = format!("Update {}", self.name);
                press(ui, "Update", &name, Chosen::One(index))
            }
        }
    }
}
