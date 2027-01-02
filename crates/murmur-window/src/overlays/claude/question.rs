//! What the machine of an agent says before it changes something there, and the password.

use eframe::egui::{Key, Ui};
use murmur_proto::ClaudeChange;

use crate::{
    kit::{self, Button, Checked},
    text::{clean, one_line},
    theme,
};

/// What the machine says before it does something.
pub(super) struct Question {
    pub(super) change: ClaudeChange,
    pub(super) lines: Vec<String>,
    pub(super) is_secret: bool,
    pub(super) password: String,
}

impl Question {
    pub(super) fn title(&self) -> String {
        match &self.change {
            ClaudeChange::RemoveServer { name, .. } => format!("Remove {}?", one_line(name, 80)),
            ClaudeChange::PutServer { name, .. } => format!("Save {}?", one_line(name, 80)),
            ClaudeChange::PutMemory { file, .. } => format!("Save {}?", file.title()),
            _ => "Change it?".into(),
        }
    }

    /// Whether to do it, once that was said.
    pub(super) fn show(&mut self, ui: &mut Ui, blocked: Option<&str>) -> Option<bool> {
        kit::text(ui, "What happens:", theme::medium(theme::BODY), None);
        for line in &self.lines {
            kit::note(ui, format!("• {}", clean(line)));
        }
        let mut is_entered = false;
        if self.is_secret {
            let help = "This decides what runs on that machine, so the PIN is not enough.";
            let field = Checked::new("server-password", "Murmur password")
                .secret()
                .help(Some(help))
                .show(ui, &mut self.password);
            is_entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        }
        let lacks = self.is_secret && self.password.is_empty();
        let blocked = blocked.or(lacks.then_some("Enter your murmur password first"));
        let (label, is_danger) = match self.change {
            ClaudeChange::RemoveServer { .. } => ("Remove it", true),
            _ => ("Save it", false),
        };
        let chosen = ends(ui, label, is_danger, blocked);
        match is_entered && blocked.is_none() {
            true => Some(true),
            false => chosen,
        }
    }
}

/// The end of a step: to go on, or back to the one before.
pub(super) fn ends(
    ui: &mut Ui,
    label: &str,
    is_danger: bool,
    blocked: Option<&str>,
) -> Option<bool> {
    kit::controls(ui, |ui| {
        kit::right(ui, |ui| {
            let button = Button::new(label).blocked(blocked);
            let button = match is_danger {
                true => button.danger(),
                false => button.primary(),
            };
            let goes = ui.add(button).clicked();
            let is_back = ui.add(Button::new("Back")).clicked();
            (goes || is_back).then_some(goes)
        })
    })
}
