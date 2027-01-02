//! Asks for the murmur password, once after the window is new, and for what needs it each
//! time. It is held only while this is open.

use eframe::egui::{Key, Ui};
use murmur_proto::{Failure, LoginAsk, Request, Secret};

use super::{Next, Overlay, focus_once};
use crate::{
    action::Action,
    app::App,
    control,
    kit::{self, Button, Field},
};

/// What waits for the login: in which room, unless it is the shown one.
type Held = (Option<String>, Action, Request);

#[derive(Default)]
pub struct LogIn {
    held: Vec<Held>,
    /// The Human is logged in, but this needs the password each time.
    is_again: bool,
    /// The dialog that was open when it was needed.
    under: Option<Box<Overlay>>,
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// Something was refused for want of a login. What had a secret in it is not kept, so it
/// has to be done again.
pub fn needed(
    app: &mut App,
    (room, action, request): (Option<String>, Action, Option<Request>),
    failure: Failure,
) {
    let code = failure.code.clone();
    let held = match request {
        Some(request) => Some((room, action, request)),
        None => {
            app.refused(room.as_deref(), &action, failure);
            None
        }
    };
    hold(&mut app.overlay, held, &code);
}

/// Asks for the password, and then does what waits. Without that it only logs in.
pub fn hold(overlay: &mut Option<Overlay>, held: Option<Held>, code: &str) {
    if let Some(Overlay::LogIn(open)) = overlay {
        open.held.extend(held);
        return;
    }
    *overlay = Some(Overlay::LogIn(LogIn {
        held: held.into_iter().collect(),
        is_again: code == control::NEEDS_LOGIN[1],
        under: overlay.take().map(Box::new),
        ..LogIn::default()
    }));
}

impl LogIn {
    pub fn refused(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.waiting = false;
        self.focused = false;
    }

    pub fn accepted(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
        app.logged_in();
        for (room, action, request) in self.held {
            app.act_again(room, action, request);
        }
    }

    /// Nothing that was waiting happens.
    pub fn cancelled(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
        for (room, action, _) in self.held {
            let failure = Failure {
                code: control::NEEDS_LOGIN[0].into(),
                message: "the password was not entered".into(),
                why: "murmur asks for it before you can act".into(),
                fix: "try again and enter your murmur password".into(),
            };
            app.refused(room.as_deref(), &action, failure);
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let login = app.model.status.as_ref();
        let login = login.and_then(|status| status.login.as_ref());
        let is_behind = login.is_some_and(|login| login.is_behind);
        let (title, about) = match self.is_again {
            _ if is_behind => (
                "Enter the password from before",
                "Your password changed on another machine. Enter the one from before the change, \
                 and this machine takes the new one.",
            ),
            true => (
                "Enter your murmur password",
                "This needs it each time, also when you are logged in.",
            ),
            false => (
                "Log in",
                "It shows that you sit here, and not a program. The window then stays logged in \
                 until the computer restarts.",
            ),
        };
        if super::title(ui, title) {
            return Next::Close;
        }
        kit::note(ui, about);
        let from = app.model.status.as_ref();
        let from = from.and_then(|status| status.login.as_ref()?.from_room.as_ref());
        if let Some(room) = from {
            kit::note(
                ui,
                format!(
                    "Your murmur password is the one that the room {room} had. It counts for all \
                     of murmur now."
                ),
            );
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        self.focused &= !enter;
        let name = match is_behind {
            true => "Murmur password from before",
            false => "Murmur password",
        };
        let field = Field::new(("pin", "login"), name).secret();
        let field = field.show(ui, &mut self.password);
        focus_once(&mut self.focused, &field);
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let missing = match (self.waiting, self.password.is_empty()) {
            (true, _) => Some("Checking the password"),
            (false, true) => Some("Enter your murmur password first"),
            (false, false) => None,
        };
        ui.add_space(4.0);
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = app.model.blocked().or(missing);
                let label = if self.is_again { "Continue" } else { "Log in" };
                let go = Button::new(label).primary().blocked(blocked);
                let go = ui.add(go).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                } else if (go || enter) && blocked.is_none() {
                    self.submit(app);
                }
            });
        });
        next
    }

    fn submit(&mut self, app: &mut App) {
        let password = Secret(std::mem::take(&mut self.password));
        self.failure = None;
        // What was typed counts on the connection for the room of what waits.
        let room = self.held.first().and_then(|(room, ..)| room.clone());
        let once = false;
        let request = Request::Login(LoginAsk::In { password, once });
        self.waiting = app.act_for(room, Action::LogIn, request);
    }
}
