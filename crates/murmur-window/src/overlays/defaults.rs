//! Sets, changes or removes the password or the PIN that new rooms can begin
//! with. What is typed is held only while this is open.

use eframe::egui::{Id, Key, Ui};
use murmur_proto::{DefaultsAsk, Failure, Request, Secret};

use super::{Next, focus_once, room::SHORTEST};
use crate::{
    action::PinChange,
    app::App,
    kit::{self, Button, Checked, Refused},
    manage::{Kept, Manage},
    views::defaults::word,
};

pub struct DefaultEdit {
    kept: Kept,
    change: PinChange,
    current: String,
    new: String,
    repeated: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 3] {
    ["current", "new", "repeated"]
        .map(|name| Id::unique(("field", Id::unique(("checked", ("default", name))))))
}

impl DefaultEdit {
    pub fn new(kept: Kept, change: PinChange) -> Self {
        Self {
            kept,
            change,
            current: String::new(),
            new: String::new(),
            repeated: String::new(),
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

    fn differ(&self) -> Option<String> {
        let what = self.kept.word();
        (self.new != self.repeated).then(|| format!("The two {what}s differ"))
    }

    fn is_short(&self) -> bool {
        self.kept == Kept::Password && self.new.chars().count() < SHORTEST
    }

    /// The first thing that is missing.
    fn missing(&self) -> Option<String> {
        let what = self.kept.word();
        if self.waiting {
            return Some("Working on it".into());
        }
        if self.change != PinChange::Set && self.current.is_empty() {
            return Some(format!("Enter the default {what} until now"));
        }
        if self.change == PinChange::Remove {
            return None;
        }
        if self.new.is_empty() {
            return Some(format!("Enter the new default {what}"));
        }
        if self.is_short() {
            return Some(format!("At least {SHORTEST} characters"));
        }
        self.differ()
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let what = self.kept.word();
        let word = word(self.change);
        if super::title(ui, &format!("{word} the default {what}")) {
            return Next::Close;
        }
        let about = self.kept.about();
        kit::note(ui, format!("{about} Rooms that are there keep theirs."));
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        self.fields(ui);
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let missing = self.missing();
        let blocked = app.model.blocked().or(missing.as_deref());
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(word).primary().blocked(blocked);
                let pressed = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                } else if (pressed || enter) && blocked.is_none() {
                    self.submit(app);
                }
            });
        });
        next
    }

    fn fields(&mut self, ui: &mut Ui) {
        let what = self.kept.word();
        let mut first = None;
        if self.change != PinChange::Set {
            let label = format!("Default {what} until now");
            let field = Checked::new(("default", "current"), &label)
                .secret()
                .show(ui, &mut self.current);
            first = Some(field);
        }
        if self.change != PinChange::Remove {
            let plain = |what: String| Refused {
                what,
                why: String::new(),
                instead: None,
            };
            let short = !self.new.is_empty() && self.is_short();
            let short = short.then(|| plain(format!("At least {SHORTEST} characters")));
            let differ = self.differ().filter(|_| !self.repeated.is_empty());
            let differ = differ.map(plain);
            let field = Checked::new(("default", "new"), &format!("New default {what}"))
                .help(Some(
                    "murmur cannot show it again, so keep it somewhere safe.",
                ))
                .refused(short.as_ref())
                .secret()
                .show(ui, &mut self.new);
            first = first.or(Some(field));
            Checked::new(("default", "repeated"), "The same again")
                .refused(differ.as_ref())
                .secret()
                .show(ui, &mut self.repeated);
        }
        if let Some(first) = first {
            focus_once(&mut self.focused, &first);
        }
    }

    fn submit(&mut self, app: &mut App) {
        let current = Secret(std::mem::take(&mut self.current));
        let new = Secret(std::mem::take(&mut self.new));
        self.repeated.clear();
        self.failure = None;
        let current = (self.change != PinChange::Set).then_some(current);
        let new = (self.change != PinChange::Remove).then_some(new);
        let ask = match self.kept {
            Kept::Password => DefaultsAsk::Password { new, current },
            Kept::Pin => DefaultsAsk::Pin { new, current },
        };
        let action = Manage::Default(self.kept, self.change).into();
        self.waiting = app.act(action, Request::Defaults(ask));
    }
}
