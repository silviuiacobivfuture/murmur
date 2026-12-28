//! Enters the session of another Human with the code of an invitation.

use eframe::egui::{Key, ScrollArea, Ui};
use murmur_core::{Diagnostic, Label};
use murmur_proto::{Failure, Invitation, Request, Secret, Status};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Field},
    people,
    theme::{self, Tone},
};

pub struct Accept {
    code: String,
    machine: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

impl Accept {
    /// Suggests the name that this machine has already.
    pub fn new(status: Option<&Status>) -> Self {
        let machines = status.map_or(&[][..], |status| &status.machines);
        let this = machines.iter().find(|machine| machine.is_this);
        Self {
            code: String::new(),
            machine: this.map_or_else(String::new, |machine| machine.name.to_string()),
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn refused(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.waiting = false;
        self.focused = false;
    }

    /// Whether this becomes a machine of whoever made the invitation.
    fn is_own(&self) -> bool {
        let invitation = self.code.trim().parse::<Invitation>();
        invitation.is_ok_and(|invitation| invitation.is_own)
    }

    fn check(&self) -> Result<Label, String> {
        let code = self.code.trim();
        if code.is_empty() {
            return Err("Paste the invitation first".into());
        }
        // Before anything is sent, so that nobody waits in vain.
        if code.parse::<Invitation>().is_err() {
            return Err("This is not a whole invitation".into());
        }
        if self.machine.trim().is_empty() {
            return Err("Enter a name for this machine first".into());
        }
        let machine = self.machine.trim().parse::<Label>();
        machine.map_err(|error| error.why())
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if super::title(ui, "Accept an invitation") {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let own = self.is_own();
        let space = (ui.available_height() - 250.0).max(110.0);
        ScrollArea::vertical()
            .max_height(space)
            .show(ui, |ui| match own {
                true => {
                    kit::text(
                        ui,
                        people::OWN_MACHINE,
                        theme::regular(theme::BODY),
                        Some(Tone::Warn),
                    );
                }
                false => people::trust(ui),
            });
        ui.add_space(4.0);
        let field = Field::new(("pin", "code"), "The invitation you received");
        let field = field.show(ui, &mut self.code);
        focus_once(&mut self.focused, &field);
        Field::new("accept machine", "Name of this machine in that session")
            .show(ui, &mut self.machine);
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let checked = self.check();
        let missing = checked.as_ref().err().map(String::as_str);
        let small = theme::regular(theme::SMALL);
        if self.waiting {
            let text = "Joining. This can take half a minute";
            kit::text(ui, text, small, Some(Tone::Plain));
        } else if let Some(missing) = missing.filter(|_| !self.code.trim().is_empty()) {
            kit::text(ui, missing, small, Some(Tone::Warn));
        }
        let waiting = self.waiting.then_some("Joining");
        let blocked = app.model.blocked().or(waiting).or(missing);
        let join = match own {
            true => "I made it, join",
            false => "Join this session",
        };
        let (pressed, next) = super::buttons(ui, join, blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok(machine) = checked
        {
            self.failure = None;
            let request = Request::AcceptInvitation {
                code: Secret(self.code.trim().to_owned()),
                machine,
                another: true,
                own,
            };
            self.waiting = app.act(Action::Accept, request);
        }
        next
    }
}
