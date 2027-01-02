//! The commands that ran in an agent, as they stand between the messages of its chat.

use eframe::egui::{Label, RichText, Ui};
use murmur_proto::{CommandRun, RunState};

use super::message;
use crate::{
    icons,
    kit::{self, Button},
    looks::Whose,
    overlays::failure_lines,
    text,
    theme::{self, Tone},
};

pub fn typed_of(run: &CommandRun) -> String {
    match run.words.as_str() {
        "" => format!("/{}", run.command),
        words => format!("/{} {words}", run.command),
    }
}

/// Draws one. Returns whether it is to be put into the field again.
pub fn draw(ui: &mut Ui, run: &CommandRun, may_repeat: bool) -> bool {
    let (glyph, word, tone) = match &run.state {
        RunState::Waits => (
            icons::HOURGLASS,
            "Runs when the turn of the agent is over",
            Tone::Plain,
        ),
        RunState::Works => (icons::LIGHTNING, "The agent works on it", Tone::Agent),
        RunState::Done { .. } => (icons::CHECK_CIRCLE, "Done", Tone::Good),
        RunState::Failed { .. } => (icons::WARNING_CIRCLE, "It did not work", Tone::Bad),
    };
    let typed = text::clean(&typed_of(run));
    let mut is_again = false;
    // What came of it can be long, so it takes the whole width.
    message::said(ui, Some((Whose::Me, "")), |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let by = run.by.as_ref().map_or("You", |by| by.as_str());
        kit::small(ui, format!("{by}, {}", text::when(run.at, text::now())));
        let words = RichText::new(typed).font(theme::medium(theme::BODY));
        ui.add(Label::new(words).wrap().selectable(true));
        kit::badge(ui, glyph, word, tone);
        match &run.state {
            RunState::Done { text, is_cut, .. } => {
                let said = text::clean(text);
                match said.trim() {
                    "" => {
                        kit::note(ui, "It said nothing.");
                    }
                    said => {
                        let words = RichText::new(said).font(theme::regular(theme::BODY));
                        ui.add(Label::new(words).wrap().selectable(true));
                    }
                }
                if *is_cut {
                    kit::note(
                        ui,
                        "This is only the beginning. The terminal of the agent has all of it.",
                    );
                }
            }
            RunState::Failed { failure, .. } => {
                failure_lines(ui, failure);
                let again = Button::new("Put it in the field again").small();
                is_again = may_repeat && ui.add(again).clicked();
            }
            RunState::Waits | RunState::Works => {}
        }
    });
    is_again
}
