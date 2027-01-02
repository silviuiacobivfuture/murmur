//! The last step: what the other person can do in the worst case, and the password.

use std::collections::BTreeSet;

use eframe::egui::{CornerRadius, Frame, Label, Margin, RichText, Ui};
use murmur_proto::{Failure, ShareLevel};

use super::{Give, own};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked, Refused},
    overlays::failure_lines,
    share::words,
    text,
    theme::{self, Palette, Tone},
};

/// How much of its colour the ground of a warning has.
const GRAVE: f32 = 0.12;

impl Give {
    /// What is shared, in the words of the worst case.
    fn warning(&self) -> (&'static str, Vec<String>) {
        let name = self.name();
        let all: Vec<_> = self.machines.iter().map(|one| one.as_str()).collect();
        let on = all.join(" and ");
        match self.level {
            ShareLevel::View => (
                "What you share",
                vec![
                    format!("{name} can read all messages of these agents, also the older ones."),
                    format!("What {name} read cannot be taken back."),
                ],
            ),
            ShareLevel::Answer => (
                "This is a high risk",
                vec![
                    format!(
                        "Your agents work with your user account on {on}. If {name} allows a \
                         command, it runs there."
                    ),
                    "A command can read, change and delete your files, also outside the project."
                        .into(),
                    "What an agent did or sent cannot be taken back.".into(),
                ],
            ),
            ShareLevel::Full => (
                "This is a high risk",
                vec![
                    format!(
                        "Your agents work with your user account on {on}. {name} can tell them \
                         what to do."
                    ),
                    format!(
                        "So {name} can read and change what your agents can, also outside the \
                         project."
                    ),
                    "What an agent read or sent cannot be taken back.".into(),
                ],
            ),
        }
    }

    /// Returns whether Enter goes on from here. In the first field it goes to the next one.
    pub(super) fn last(&mut self, app: &mut App, ui: &mut Ui) -> bool {
        self.explain(ui);
        self.reach(app, ui);
        let mut focus = std::mem::take(&mut self.focus);
        let mut goes_on = true;
        if self.level == ShareLevel::Full {
            let name = self.name().to_owned();
            let typed = self.typed.trim().to_lowercase();
            let is_wrong = !typed.is_empty() && !name.to_lowercase().starts_with(&typed);
            let wrong = is_wrong.then(|| Refused {
                what: format!("This is not {name}"),
                why: String::new(),
                instead: None,
            });
            let label = format!("Type the name of the person: {name}");
            let field = Checked::new("give name", &label)
                .refused(wrong.as_ref())
                .show(ui, &mut self.typed);
            if focus && self.failure.is_none() {
                focus = false;
                field.request_focus();
            }
            if field.lost_focus() && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter)) {
                goes_on = false;
                focus = self.is_named();
            }
        }
        let field = Checked::new("give password", "Your murmur password")
            .secret()
            .show(ui, &mut self.password);
        if focus {
            field.request_focus();
        }
        if !has_password(app) {
            let words = "You have no murmur password yet. Choose one first.";
            kit::sign(ui, icons::WARNING, words, Tone::Warn);
            if ui.add(Button::new("Open the settings")).clicked() {
                app.open_password(ui.ctx());
            }
        }
        if let Some(failure) = &self.failure {
            let shown = ui.scope(|ui| refusal(ui, failure, self.name(), &app.this_machine_name()));
            // On a phone it is below what can be seen.
            if focus {
                shown.response.scroll_to_me(None);
            }
        }
        goes_on
    }

    fn explain(&self, ui: &mut Ui) {
        let p = Palette::of(ui);
        let (title, lines) = self.warning();
        let is_grave = self.is_serious();
        let (color, fill) = match is_grave {
            true => (p.bad, p.card.lerp_to_gamma(p.bad, GRAVE)),
            false => (p.text, p.raised),
        };
        Frame::new()
            .fill(fill)
            .corner_radius(CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 6.0;
                kit::line(ui, 22.0, |ui| {
                    match is_grave {
                        true => kit::icon_in(ui, icons::WARNING, theme::ICON_LIST, color),
                        false => kit::icon_in(ui, icons::USER_CHECK, theme::ICON_LIST, p.shared),
                    };
                    kit::text_in(ui, title, theme::bold(theme::BODY), color);
                });
                for line in lines {
                    let line = RichText::new(line).font(theme::regular(theme::BODY));
                    ui.add(Label::new(line.color(color)).wrap());
                }
            });
    }

    /// The machines and folders that they get at.
    fn reach(&self, app: &App, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let font = theme::medium(theme::SMALL);
            kit::text(ui, "In reach:", font, Some(Tone::Plain));
            for machine in own(app) {
                if !self.machines.contains(&machine.name) {
                    continue;
                }
                let agents = &machine.agents;
                let count = text::plural(agents.len() as u64, "agent", "agents");
                let folders = agents.iter().map(|one| one.folder.clone());
                let folders: BTreeSet<_> = folders
                    .filter(|one| !one.is_empty())
                    .map(|one| text::one_line(&one, 80))
                    .collect();
                let word = match folders.len() {
                    0 => String::new(),
                    1 => ", folder ".into(),
                    _ => ", folders ".into(),
                };
                let folders: Vec<_> = folders.into_iter().collect();
                let folders = folders.join(", ");
                kit::details(ui, format!("{}: {count}{word}{folders}", machine.name));
            }
        });
    }
}

fn has_password(app: &App) -> bool {
    let status = app.model.status.as_ref();
    let login = status.and_then(|status| status.login.as_ref());
    login.is_none_or(|login| login.has_password)
}

/// What is known is said in plain words, and the rest as the daemon says it.
fn refusal(ui: &mut Ui, failure: &Failure, name: &str, machine: &str) {
    let Some(known) = words::not_given(failure, name, machine) else {
        return failure_lines(ui, failure);
    };
    let keep = [name, machine];
    let sentence = |words: &str| {
        let words = text::sentence(words.trim_end_matches('.').to_owned(), &keep);
        format!("{words}.")
    };
    let title = RichText::new(sentence(&known.message)).font(theme::medium(theme::BODY));
    let color = Palette::of(ui).bad;
    ui.add(Label::new(title.color(color)).wrap());
    let rest = format!("{} {}", sentence(&known.why), sentence(&known.fix));
    kit::note(ui, rest);
}
