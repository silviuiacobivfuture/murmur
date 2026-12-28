//! Asks for the PIN, and sets, changes or removes it. The PIN is held
//! only while this is open.

use eframe::egui::{Id, Key, TextEdit, Ui};
use murmur_proto::{Failure, Request, Secret};

use super::{Next, Overlay, focus_once};
use crate::{
    action::{Action, PinChange},
    app::App,
    kit::{self, Button, Field},
    names::Renames,
    theme::{self, Tone},
};

enum Purpose {
    /// Holds the actions that wait for it.
    Unlock(Vec<(Action, Request)>),
    Edit(PinChange),
}

pub struct PinPrompt {
    purpose: Purpose,
    /// The ID of the session whose PIN it is, if that one is not shown.
    session: Option<String>,
    /// The dialog that was open when the PIN was needed.
    under: Option<Box<Overlay>>,
    /// The dialog to open once the PIN was given.
    then: Option<Box<Overlay>>,
    current: String,
    new: String,
    repeated: String,
    /// The session password, for the first PIN.
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// Keeps an action until the PIN is given, and asks for it.
pub fn hold(
    overlay: &mut Option<Overlay>,
    session: Option<String>,
    action: Action,
    request: Request,
) {
    if let Some(prompt) = of(overlay, session.as_deref())
        && let Purpose::Unlock(held) = &mut prompt.purpose
    {
        held.push((action, request));
        return;
    }
    let mut prompt = PinPrompt::new(Purpose::Unlock(vec![(action, request)]));
    prompt.session = session;
    prompt.under = overlay.take().map(Box::new);
    *overlay = Some(Overlay::Pin(prompt));
}

/// The open question for the PIN of a session. That of another one can be above
/// it.
pub fn of<'a>(
    overlay: &'a mut Option<Overlay>,
    session: Option<&str>,
) -> Option<&'a mut PinPrompt> {
    let mut next = overlay.as_mut();
    while let Some(Overlay::Pin(prompt)) = next {
        if prompt.session.as_deref() == session {
            return Some(prompt);
        }
        next = prompt.under.as_deref_mut();
    }
    None
}

/// Takes that question away. What is above and below it stays.
pub fn take(overlay: &mut Option<Overlay>, session: Option<&str>) -> Option<PinPrompt> {
    let Some(Overlay::Pin(mut prompt)) = overlay.take_if(|open| matches!(open, Overlay::Pin(_)))
    else {
        return None;
    };
    let mut under = prompt.under.take().map(|under| *under);
    if prompt.session.as_deref() == session {
        *overlay = under;
        return Some(prompt);
    }
    let found = take(&mut under, session);
    prompt.under = under.map(Box::new);
    *overlay = Some(Overlay::Pin(prompt));
    found
}

/// Opens a dialog for something that needs the PIN, after asking for it.
pub fn before(app: &mut App, dialog: Overlay) {
    app.overlay = Some(if app.model.is_locked() {
        let mut prompt = PinPrompt::unlock();
        prompt.then = Some(Box::new(dialog));
        Overlay::Pin(prompt)
    } else {
        dialog
    });
}

impl PinPrompt {
    fn new(purpose: Purpose) -> Self {
        Self {
            purpose,
            session: None,
            under: None,
            then: None,
            current: String::new(),
            new: String::new(),
            repeated: String::new(),
            password: String::new(),
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn unlock() -> Self {
        Self::new(Purpose::Unlock(Vec::new()))
    }

    pub fn edit(change: PinChange) -> Self {
        Self::new(Purpose::Edit(change))
    }

    pub fn renamed(&mut self, renames: &Renames) {
        if let Purpose::Unlock(held) = &mut self.purpose {
            for (action, _) in held {
                if let Action::Send(to) = action {
                    *to = renames.recipient(to);
                }
            }
        }
        if let Some(under) = &mut self.under {
            under.renamed(renames);
        }
    }

    pub fn refused(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.waiting = false;
        self.focused = false;
        self.current.clear();
        self.password.clear();
    }

    /// Carries out what was waiting, once.
    pub fn accepted(self, app: &mut App) {
        if let Some(then) = self.then {
            app.overlay = Some(*then);
        }
        if let Purpose::Unlock(held) = self.purpose {
            for (action, request) in held {
                app.act_again(self.session.clone(), action, request);
            }
        }
    }

    /// Nothing that was waiting happens.
    pub fn cancelled(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
        if let Purpose::Unlock(held) = self.purpose {
            for (action, _) in held {
                app.refused(
                    self.session.as_deref(),
                    &action,
                    Failure {
                        code: crate::control::LOCKED.into(),
                        message: "the PIN was not entered".into(),
                        why: "this session asks for a PIN before you can act".into(),
                        fix: "try again and enter the PIN".into(),
                    },
                );
            }
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, about, button) = match &self.purpose {
            Purpose::Unlock(held) if held.is_empty() => (
                "Unlock",
                "Your own actions then work until the window locks again.",
                "Unlock",
            ),
            Purpose::Unlock(_) => (
                "Enter your PIN",
                "This session asks for it before you can act. What you asked for then happens.",
                "Continue",
            ),
            Purpose::Edit(PinChange::Set) => (
                "Set a PIN",
                "It applies to the whole session. The window never stores it, so keep it \
                 somewhere safe. The session password shows that you set it and not a program.",
                "Set PIN",
            ),
            Purpose::Edit(PinChange::Change) => (
                "Change the PIN",
                "It applies to the whole session.",
                "Change PIN",
            ),
            Purpose::Edit(PinChange::Remove) => (
                "Remove the PIN",
                "Anything that can run commands on your machines can then act as you.",
                "Remove PIN",
            ),
        };
        // Each session has its own PIN, so it has to be clear which one is meant.
        let other = self.session.as_deref();
        let title = other.map_or_else(
            || title.to_owned(),
            |id| format!("Enter the PIN of {}", app.session_called(id)),
        );
        if super::title(ui, &title) {
            return Next::Close;
        }
        kit::note(ui, about);
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let (asks_current, asks_new) = match self.purpose {
            Purpose::Unlock(_) | Purpose::Edit(PinChange::Remove) => (true, false),
            Purpose::Edit(PinChange::Change) => (true, true),
            Purpose::Edit(PinChange::Set) => (false, true),
        };
        // Who was invited to this session has none.
        let mut sessions = app.model.status.iter().flat_map(|status| &status.sessions);
        let asks_password =
            asks_new && !asks_current && !sessions.any(|one| one.is_shown && !one.is_own);
        for (shown, name, hint, value) in [
            (
                asks_current,
                "current",
                if asks_new { "Current PIN" } else { "PIN" },
                &mut self.current,
            ),
            (
                asks_password,
                "password",
                "Session password",
                &mut self.password,
            ),
            (asks_new, "new", "New PIN", &mut self.new),
            (asks_new, "repeated", "New PIN again", &mut self.repeated),
        ] {
            if shown {
                let field = Field::new(("pin", name), hint).secret().show(ui, value);
                focus_once(&mut self.focused, &field);
            }
        }
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let missing = if self.waiting {
            Some("Checking the PIN")
        } else if asks_password && self.password.is_empty() {
            Some("Enter the session password first")
        } else if (asks_current && self.current.is_empty()) || (asks_new && self.new.is_empty()) {
            Some("Enter the PIN first")
        } else if asks_new && self.new != self.repeated {
            Some("The two new PINs differ")
        } else {
            None
        };
        if asks_new && !self.repeated.is_empty() && self.new != self.repeated {
            let differ = "The two new PINs differ";
            kit::text(ui, differ, theme::regular(theme::SMALL), Some(Tone::Warn));
        }
        ui.add_space(4.0);
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = app.model.blocked().or(missing);
                let go = ui
                    .add(Button::new(button).primary().blocked(blocked))
                    .clicked();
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
        let current = Secret(std::mem::take(&mut self.current));
        let new = Secret(std::mem::take(&mut self.new));
        let password = Some(Secret(std::mem::take(&mut self.password)));
        self.repeated.clear();
        self.failure = None;
        let (action, request) = match self.purpose {
            Purpose::Unlock(_) => (Action::Unlock, Request::Unlock { pin: current }),
            Purpose::Edit(change) => {
                let request = Request::SetPin {
                    current: (change != PinChange::Set).then_some(current),
                    new: (change != PinChange::Remove).then_some(new),
                    password: password.filter(|password| !password.0.is_empty()),
                };
                (Action::SetPin(change), request)
            }
        };
        self.waiting = app.act_for(self.session.clone(), action, request);
    }
}

/// Text fields remember earlier text for undo, which must not include a PIN
/// or a password.
pub fn forget(ctx: &eframe::egui::Context) {
    for name in ["current", "new", "repeated", "password", "session", "code"] {
        let id = Id::unique(("field", ("pin", name)));
        if let Some(mut state) = TextEdit::load_state(ctx, id) {
            state.clear_undoer();
            TextEdit::store_state(ctx, id, state);
        }
    }
}
