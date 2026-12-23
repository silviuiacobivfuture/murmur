//! Gives a machine another name.

use eframe::egui::{Key, Ui};
use murmur_core::{Diagnostic, Label, MachineId};
use murmur_proto::{MachineInfo, Request};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field},
    theme::{self, Tone},
};

pub struct Rename {
    /// The name can change while this is open; the key cannot.
    machine: MachineId,
    name: String,
    focused: bool,
}

impl Rename {
    pub fn new(machine: &MachineInfo) -> Self {
        Self {
            machine: machine.id,
            name: machine.name.to_string(),
            focused: false,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let Some(from) = app.model.machine(self.machine).map(|m| m.name.clone()) else {
            return Next::Close;
        };
        if super::title(ui, &format!("Rename {from}")) {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let field = Field::new("machine name", "New name").show(ui, &mut self.name);
        // Enter takes the focus away, also when the name is refused.
        self.focused &= !enter;
        focus_once(&mut self.focused, &field);
        let problem = check(app, self.name.trim(), &from);
        match &problem {
            Err(reason) if !matches!(self.name.trim(), name if name.is_empty() || name == from.as_str()) =>
            {
                kit::text(ui, reason, theme::regular(theme::SMALL), Some(Tone::Warn));
            }
            _ => {
                kit::faint(ui, format!("Its agents become agent@{}", self.name.trim()));
            }
        }
        ui.add_space(4.0);
        let mut next = Next::Stay;
        kit::line(ui, theme::CONTROL, |ui| {
            kit::right(ui, |ui| {
                let reason = problem.as_ref().err().map(String::as_str);
                let blocked = app.model.blocked().or(reason);
                let clicked = ui
                    .add(Button::new("Rename").primary().blocked(blocked))
                    .clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
                if (clicked || (enter && blocked.is_none()))
                    && next == Next::Stay
                    && let Ok(name) = &problem
                {
                    app.act(
                        Action::RenameMachine {
                            from: from.clone(),
                            to: name.clone(),
                        },
                        Request::RenameMachine {
                            machine: from.clone(),
                            name: name.clone(),
                        },
                    );
                    next = Next::Close;
                }
            });
        });
        next
    }
}

fn check(app: &App, name: &str, from: &Label) -> Result<Label, String> {
    let label: Label = name
        .parse()
        .map_err(|error: murmur_core::CoreError| error.why())?;
    if label == *from {
        return Err("This is its name already".into());
    }
    let mut machines = app.model.status.iter().flat_map(|status| &status.machines);
    if machines.any(|machine| machine.name == label) {
        return Err("Another machine has this name".into());
    }
    Ok(label)
}
