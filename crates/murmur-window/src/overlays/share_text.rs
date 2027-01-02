//! Puts a text on the shared clipboard without the keys for it.

use eframe::egui::{Key, Ui};
use murmur_proto::Failure;

use super::{Next, failure_lines, focus_once, task_fields};
use crate::app::App;

#[derive(Default)]
pub struct ShareText {
    text: String,
    focused: bool,
    waits: bool,
    failure: Option<Failure>,
}

impl ShareText {
    /// The text stays, and what failed is said below it.
    pub fn refused(&mut self, failure: Failure) {
        self.waits = false;
        self.failure = Some(failure);
    }

    pub fn is_sent(&self) -> bool {
        self.waits
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "Share a text") {
            return Next::Close;
        }
        let help = format!(
            "It goes to the clipboard of all your machines. {}.",
            app.how_to_paste()
        );
        let field = task_fields::long(ui, "Text", &mut self.text, Some(&help), false);
        focus_once(&mut self.focused, &field);
        if let Some(failure) = &self.failure {
            failure_lines(ui, failure);
        }
        let missing = match (self.waits, self.text.trim().is_empty()) {
            (true, _) => Some("It is on its way"),
            (_, true) => Some("Write or paste a text first"),
            _ => None,
        };
        let blocked = app.model.blocked().or(missing);
        let is_free = blocked.is_none();
        let enter = ui.input(|input| input.modifiers.command && input.key_pressed(Key::Enter));
        let label = if self.waits { "Sharing" } else { "Share" };
        let (pressed, next) = super::buttons(ui, label, blocked);
        if (pressed || enter) && next == Next::Stay && is_free {
            self.waits = true;
            self.failure = None;
            app.share_text(self.text.clone());
        }
        next
    }
}
