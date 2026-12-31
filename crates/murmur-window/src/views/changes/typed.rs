//! A command that somebody typed in a Claude, on its card.

use eframe::egui::Ui;
use murmur_core::Label;
use murmur_proto::{Change, ChangeInfo};

use super::Facts;
use crate::{kit, text};

pub fn is_typed(info: &ChangeInfo) -> bool {
    matches!(info.change, Some(Change::Typed { .. }))
}

/// The command is there in full, since one click allows it.
pub(super) fn facts(machine: &Label, command: &str) -> Facts {
    Facts {
        command: Some(text::clean(command)),
        ..Facts::new("Runs once on", None, machine.to_string())
    }
}

/// What the Human must know before that click.
pub(super) fn notes(ui: &mut Ui, info: &ChangeInfo) {
    if let Some(outcome) = info.outcome.as_ref().filter(|_| is_typed(info)) {
        for note in &outcome.notes {
            kit::note(ui, text::clean(note));
        }
    }
}
