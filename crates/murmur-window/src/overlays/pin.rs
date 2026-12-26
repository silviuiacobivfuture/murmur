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
    /// The dialog that was open when the PIN was needed.
    under: Option<Box<Overlay>>,
    /// The dialog to open once the PIN was given.
    then: Option<Box<Overlay>>,
    current: String,
    new: String,
    repeated: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// Keeps an action until the PIN is given, and asks for it.
pub fn hold(overlay: &mut Option<Overlay>, action: Action, request: Request) {
    if let Some(Overlay::Pin(prompt)) = overlay
        && let Purpose::Unlock(held) = &mut prompt.purpose
    {
        held.push((action, request));
        return;
    }
    let mut prompt = PinPrompt::new(Purpose::Unlock(vec![(action, request)]));
    prompt.under = overlay.take().map(Box::new);
    *overlay = Some(Overlay::Pin(prompt));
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
            under: None,
            then: None,
            current: String::new(),
            new: String::new(),
            repeated: String::new(),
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
    }

    /// Carries out what was waiting, once.
    pub fn accepted(self, app: &mut App) {
        app.overlay = self.then.or(self.under).map(|next| *next);
        if let Purpose::Unlock(held) = self.purpose {
            for (action, request) in held {
                app.act_again(action, request);
            }
        }
    }

    /// Nothing that was waiting happens.
    pub fn cancelled(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
        if let Purpose::Unlock(held) = self.purpose {
            for (action, _) in held {
                app.refused(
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
                 somewhere safe.",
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
        if super::title(ui, title) {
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
        for (shown, name, hint, value) in [
            (
                asks_current,
                "current",
                if asks_new { "Current PIN" } else { "PIN" },
                &mut self.current,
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
        kit::line(ui, theme::CONTROL, |ui| {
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
        self.repeated.clear();
        self.failure = None;
        let (action, request) = match self.purpose {
            Purpose::Unlock(_) => (Action::Unlock, Request::Unlock { pin: current }),
            Purpose::Edit(change) => {
                let request = Request::SetPin {
                    current: (change != PinChange::Set).then_some(current),
                    new: (change != PinChange::Remove).then_some(new),
                };
                (Action::SetPin(change), request)
            }
        };
        self.waiting = app.act(action, request);
    }
}

/// Text fields remember earlier text for undo, which must not include a PIN
/// or a password.
pub fn forget(ctx: &eframe::egui::Context) {
    for name in ["current", "new", "repeated", "session", "code"] {
        let id = Id::unique(("field", ("pin", name)));
        if let Some(mut state) = TextEdit::load_state(ctx, id) {
            state.clear_undoer();
            TextEdit::store_state(ctx, id, state);
        }
    }
}
