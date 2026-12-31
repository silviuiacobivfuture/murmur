//! Allows terminals on a machine. A machine that does not know this one's word asks for
//! the password of the room as well, which is held only while this is open.

use eframe::egui::{Key, Ui};
use murmur_core::MachineId;
use murmur_proto::{Failure, Request, Secret, SshAsk, SshInfo};

use super::{Next, failure_lines, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field},
    text,
    theme::{self, Tone},
};

/// Then the password of the room helps.
const PASSWORD: [&str; 3] = ["proof.password", "proof.paused", "proof.wrong_password"];

pub struct AllowSsh {
    machine: MachineId,
    user: String,
    is_paused: bool,
    needs_password: bool,
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

impl AllowSsh {
    pub fn new(machine: MachineId, info: &SshInfo) -> Self {
        Self {
            machine,
            user: text::one_line(&info.user, 60),
            is_paused: info.is_paused,
            needs_password: false,
            password: String::new(),
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let Some(machine) = app.model.machine(self.machine) else {
            return Next::Close;
        };
        let name = machine.name.clone();
        if super::whole_title(ui, &format!("Allow terminals on {name}?")) {
            return Next::Close;
        }
        let user = &self.user;
        for words in [
            &format!("You can open a terminal there, as {user}. Each one needs your PIN."),
            "Your agents may ask to run one command there. You see each command first.",
            "You can take this back at any time.",
        ] {
            kit::note(ui, format!("· {words}"));
        }
        if self.is_paused {
            let words = "The PIN of the room changed since your last yes. So that yes does not \
                         count now.";
            kit::note(ui, words);
        }
        let mut entered = false;
        if self.needs_password {
            let words = format!("{name} wants the password of the room, because only you know it.");
            kit::note(ui, words);
            let label = "Room password";
            kit::text(ui, label, theme::medium(theme::BODY), None);
            let field = Field::new("allow password", label).secret();
            let field = field.show(ui, &mut self.password);
            focus_once(&mut self.focused, &field);
            entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        }
        if let Some(failure) = &self.failure {
            failure_lines(ui, failure);
        }
        if self.waiting {
            let small = theme::regular(theme::SMALL);
            kit::text(ui, "Asking the machine", small, Some(Tone::Plain));
        }
        let missing = self.needs_password && self.password.is_empty();
        let blocked = app.model.blocked();
        let blocked = blocked.or(self.waiting.then_some("Wait a moment"));
        let blocked = blocked.or(missing.then_some("Enter the room password first"));
        ui.add_space(4.0);
        let mut next = Next::Stay;
        let mut yes = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let allow = Button::new("Allow").primary().blocked(blocked);
                yes = ui.add(allow).clicked();
                let cancel = ui.add(Button::new("Cancel"));
                if !self.needs_password {
                    focus_once(&mut self.focused, &cancel);
                }
                if cancel.clicked() {
                    next = Next::Close;
                }
            });
        });
        if (yes || entered) && blocked.is_none() {
            self.waiting = true;
            self.failure = None;
            let password = std::mem::take(&mut self.password);
            let ask = SshAsk::Allow {
                machine: name.clone(),
                allowed: true,
                port: None,
                before: None,
                password: (!password.is_empty()).then_some(Secret(password)),
            };
            let action = Action::Ssh {
                machine: name,
                allowed: true,
            };
            app.act(action, Request::Ssh(ask));
        }
        next
    }

    /// The first time, the password is asked for in place of an error.
    pub fn refused(&mut self, failure: Failure) {
        self.waiting = false;
        let wants = PASSWORD.contains(&failure.code.as_str());
        if wants && !std::mem::replace(&mut self.needs_password, true) {
            self.focused = false;
            return;
        }
        self.needs_password &= wants;
        self.failure = Some(failure);
    }
}
