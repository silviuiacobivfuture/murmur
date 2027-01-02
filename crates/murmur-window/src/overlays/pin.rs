//! Asks for the PIN, and sets, changes or removes it. The PIN is held
//! only while this is open.

mod held;

pub use self::held::{before, hold, of, set_first, take};

use eframe::egui::{Id, Key, TextEdit, Ui};
use murmur_proto::{EntryId, Failure, NamedChange, Request, Secret};

use super::{Next, Overlay, focus_once, permit};
use crate::{
    action::{Action, PinChange},
    app::App,
    control,
    kit::{self, Button, Field},
    names::Renames,
    theme::{self, Tone},
};

enum Purpose {
    /// Holds the actions that wait for it.
    Unlock(Vec<(Action, Request)>),
    /// Sets the first one, for actions that need it.
    First(Vec<(Action, Request)>),
    Edit(PinChange),
}

pub struct PinPrompt {
    purpose: Purpose,
    /// The ID of the room whose PIN it is, if that one is not shown.
    room: Option<String>,
    /// The dialog that was open when the PIN was needed.
    pub(super) under: Option<Box<Overlay>>,
    /// The dialog to open once the PIN was given.
    pub(super) then: Option<Then>,
    current: String,
    new: String,
    repeated: String,
    /// The murmur password, for the first PIN.
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
    /// The password of the room takes the place of the PIN, and sets a new one.
    is_forgotten: bool,
}

/// What goes on once the PIN was given or set.
pub enum Then {
    Open(Box<Overlay>),
    /// Shows again what a change would do, which has to be worked out anew.
    Propose(NamedChange),
    /// The same for one that waits, in the room with this ID.
    Look(EntryId, String),
}

impl PinPrompt {
    fn new(purpose: Purpose) -> Self {
        Self {
            purpose,
            room: None,
            under: None,
            then: None,
            current: String::new(),
            new: String::new(),
            repeated: String::new(),
            password: String::new(),
            failure: None,
            waiting: false,
            focused: false,
            is_forgotten: false,
        }
    }

    pub fn unlock() -> Self {
        Self::new(Purpose::Unlock(Vec::new()))
    }

    /// Opens this once the PIN was right.
    pub fn before(overlay: Overlay) -> Self {
        Self {
            then: Some(Then::Open(Box::new(overlay))),
            ..Self::unlock()
        }
    }

    pub fn edit(change: PinChange) -> Self {
        Self::new(Purpose::Edit(change))
    }

    /// Goes on once the PIN was given or set.
    pub fn and_then(self, then: Then) -> Self {
        Self {
            then: Some(then),
            ..self
        }
    }

    /// Sets the first one, and then goes on.
    pub fn set_then(then: Then) -> Self {
        Self::edit(PinChange::Set).and_then(then)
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
        match self.then {
            Some(Then::Open(dialog)) => app.overlay = Some(*dialog),
            Some(Then::Propose(change)) => app.propose(change),
            Some(Then::Look(id, room)) => app.look_at_change(id, room, false),
            None => {}
        }
        if let Purpose::Unlock(held) | Purpose::First(held) = self.purpose {
            for (action, request) in held {
                app.act_again(self.room.clone(), action, request);
            }
        }
    }

    /// Nothing that was waiting happens.
    pub fn cancelled(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
        permit::cancelled(self.then, app);
        let (held, failure) = match self.purpose {
            Purpose::Unlock(held) => (
                held,
                Failure {
                    code: control::LOCKED.into(),
                    message: "the PIN was not entered".into(),
                    why: "this room asks for a PIN before you can act".into(),
                    fix: "try again and enter the PIN".into(),
                },
            ),
            Purpose::First(held) => (
                held,
                Failure {
                    code: control::NEEDS_PIN.into(),
                    message: "no PIN was set".into(),
                    why: "more would pass without you, and any program here could then allow it"
                        .into(),
                    fix: "try again and set a PIN".into(),
                },
            ),
            Purpose::Edit(_) => return,
        };
        for (action, _) in held {
            app.refused(self.room.as_deref(), &action, failure.clone());
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, about, button) = match &self.purpose {
            Purpose::Unlock(held) if self.is_forgotten && !held.is_empty() => (
                "Set a new PIN",
                "Your murmur password replaces the PIN that you forgot. The new PIN applies to the \
                 whole room. What you asked for then happens.",
                "Set new PIN and go on",
            ),
            _ if self.is_forgotten => (
                "Set a new PIN",
                "Your murmur password replaces the PIN that you forgot. The new PIN applies to the \
                 whole room.",
                "Set new PIN",
            ),
            Purpose::Unlock(held) if held.is_empty() => (
                "Unlock",
                "Your own actions then work until the window locks again.",
                "Unlock",
            ),
            Purpose::Unlock(_) => (
                "Enter your PIN",
                "This room asks for it before you can act. What you asked for then happens.",
                "Continue",
            ),
            Purpose::First(_) => (
                "This needs a PIN first",
                "More would pass without asking you. Without a PIN, any program that runs on your \
                 machines could allow that too. Set one, and what you asked for then happens. Your \
                 murmur password shows that it is you.",
                "Set PIN and go on",
            ),
            Purpose::Edit(PinChange::Set) => (
                "Set a PIN",
                "It applies to the whole room. The window never stores it, so keep it \
                 somewhere safe. Your murmur password shows that you set it and not a program.",
                "Set PIN",
            ),
            Purpose::Edit(PinChange::Change) => (
                "Change the PIN",
                "It applies to the whole room.",
                "Change PIN",
            ),
            Purpose::Edit(PinChange::Forgot) => (
                "Set a new PIN",
                "Your murmur password replaces the PIN that you forgot. The new PIN applies to the \
                 whole room.",
                "Set new PIN",
            ),
            Purpose::Edit(PinChange::Remove) => (
                "Remove the PIN",
                "Anything that can run commands on your machines can then act as you.",
                "Remove PIN",
            ),
        };
        // Each room has its own PIN, so it has to be clear which one is meant.
        let other = self.room.as_deref();
        let title = other.map_or_else(
            || title.to_owned(),
            |id| match self.is_forgotten {
                true => format!("Set a new PIN for {}", app.room_called(id)),
                false => format!("Enter the PIN of {}", app.room_called(id)),
            },
        );
        if super::title(ui, &title) {
            return Next::Close;
        }
        kit::note(ui, about);
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let (asks_current, asks_new) = match self.purpose {
            _ if self.is_forgotten => (false, true),
            Purpose::Unlock(_) | Purpose::Edit(PinChange::Remove) => (true, false),
            Purpose::Edit(PinChange::Change) => (true, true),
            Purpose::First(_) | Purpose::Edit(PinChange::Set | PinChange::Forgot) => (false, true),
        };
        // Who was only invited may have none.
        let status = app.model.status.as_ref();
        let mut rooms = status.iter().flat_map(|status| &status.rooms);
        let is_theirs = rooms.any(|one| {
            let is_meant = match other {
                Some(id) => one.id == id,
                None => one.is_shown,
            };
            is_meant && !one.is_own
        });
        let login = status.and_then(|status| status.login.as_ref());
        let has_password = !is_theirs || login.is_some_and(|login| login.has_password);
        let asks_password = asks_new && !asks_current && has_password;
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
                "Murmur password",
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
            Some("Enter your murmur password first")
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
        if asks_current {
            let guest = is_theirs.then_some("Only the owner of a room can set a new PIN");
            let forgot = Button::new("Forgot the PIN?").small();
            let blocked = guest.or(self.waiting.then_some("Checking the PIN"));
            if ui.add(forgot.blocked(blocked)).clicked() {
                (self.is_forgotten, self.failure, self.focused) = (true, None, false);
                self.current.clear();
            }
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
            Purpose::Unlock(_) if !self.is_forgotten => {
                (Action::Unlock, Request::Unlock { pin: current })
            }
            _ => {
                let change = match self.purpose {
                    _ if self.is_forgotten => PinChange::Forgot,
                    Purpose::Edit(change) => change,
                    _ => PinChange::Set,
                };
                let password = password.filter(|password| !password.0.is_empty());
                let request = match (change, password) {
                    (PinChange::Forgot, Some(password)) => Request::ResetPin {
                        password,
                        new: Some(new),
                    },
                    (_, password) => Request::SetPin {
                        current: (change != PinChange::Set).then_some(current),
                        new: (change != PinChange::Remove).then_some(new),
                        password,
                    },
                };
                (Action::SetPin(change), request)
            }
        };
        self.waiting = app.act_for(self.room.clone(), action, request);
    }
}

/// Text fields remember earlier text for undo, which must not include a PIN
/// or a password.
pub fn forget(ctx: &eframe::egui::Context) {
    let fields = [
        "current", "new", "repeated", "password", "room", "code", "login",
    ];
    let start = Id::unique((
        "field",
        Id::unique(("checked", super::new_agent_allow::SECRET)),
    ));
    let ids = fields.map(|name| Id::unique(("field", ("pin", name))));
    for id in ids
        .into_iter()
        .chain(super::room::secrets())
        .chain(super::defaults::secrets())
        .chain(super::afar::secrets())
        .chain(super::own::secrets())
        .chain(super::backup::secrets())
        .chain(super::net_move::secrets())
        .chain(super::servers::secrets())
        .chain([start])
    {
        if let Some(mut state) = TextEdit::load_state(ctx, id) {
            state.clear_undoer();
            TextEdit::store_state(ctx, id, state);
        }
    }
}
