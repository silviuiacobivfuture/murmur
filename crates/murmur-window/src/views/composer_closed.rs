//! What stands in place of the field for a message where nothing can be written.

use eframe::egui::{Frame, Margin, Ui};
use murmur_core::Recipient;

use crate::{
    app::App,
    gone::Closed,
    icons,
    kit::{self, Button},
    theme::{self, Palette, Tone},
};

/// The reason in full, and a way to what was written and never sent.
pub fn show(app: &mut App, ui: &mut Ui, with: &Recipient, closed: &Closed) {
    app.talk.focus = false;
    let draft = app.talk.drafts.get(with);
    let text = draft.map(|draft| draft.text.trim_end()).unwrap_or_default();
    let text = Some(text.to_owned()).filter(|text| !text.is_empty());
    Frame::new()
        .fill(Palette::of(ui).card)
        .corner_radius(theme::ROUND)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                kit::icon(ui, icons::PROHIBIT, theme::ICON_LIST, Tone::Plain);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    kit::note(ui, &closed.reason);
                    if let Some(help) = closed.help {
                        kit::details(ui, help);
                        let start = Button::new("Start a new agent").icon(icons::PLUS);
                        if ui.add(start.blocked(app.model.blocked())).clicked() {
                            // Where the one before worked, if that is still there.
                            let machine = match with {
                                Recipient::Agent(who) => Some(&who.machine),
                                Recipient::Group(_) => None,
                            };
                            let status = app.model.status.iter();
                            let mut all = status.flat_map(|status| &status.machines);
                            let machine = all
                                .find(|one| Some(&one.name) == machine)
                                .map(|one| one.name.clone());
                            app.new_agent_on(machine, None);
                        }
                    }
                    if let Some(text) = text {
                        ui.add_space(2.0);
                        let copy = Button::new("Copy the text").icon(icons::COPY).small();
                        let copy = copy.tip("What you wrote and did not send");
                        if ui.add(copy).clicked() {
                            app.talk.copy = Some(text);
                            app.notices.done("Copied the text".into(), None);
                        }
                    }
                });
            });
        });
}
