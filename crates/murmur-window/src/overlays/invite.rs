//! Invites another Human, or a further machine of one who was invited, and
//! shows the code. The murmur password is held only while this is open.

use eframe::egui::{Key, Label as Text, RichText, ScrollArea, Ui};
use murmur_core::{Label, Named, check_name};
use murmur_proto::{Failure, Reply, Request, Secret};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Field},
    people, text,
    theme::{self, Palette, Tone},
    views::humans::invited,
};

pub struct Invite {
    /// For another Human, and not for a machine of this one.
    is_human: bool,
    /// The others do not know this Human by a name yet.
    is_unnamed: bool,
    name: String,
    own: String,
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
    made: Option<Made>,
    /// What was open when the code came, which comes back.
    under: Option<Box<super::Overlay>>,
}

struct Made {
    whom: String,
    code: Secret,
    expires: u64,
}

impl Invite {
    pub fn human(own: Option<Label>) -> Self {
        Self {
            is_human: true,
            is_unnamed: own.is_none(),
            name: String::new(),
            own: String::new(),
            password: String::new(),
            failure: None,
            waiting: false,
            focused: false,
            made: None,
            under: None,
        }
    }

    pub fn machine() -> Self {
        Self {
            is_human: false,
            ..Self::human(None)
        }
    }

    /// The code of an invitation whose dialog was closed, above what is open now.
    pub fn above(open: Option<super::Overlay>) -> Self {
        Self {
            under: open.map(Box::new),
            ..Self::machine()
        }
    }

    pub fn close(self, app: &mut App) {
        app.overlay = self.under.map(|under| *under);
    }

    pub fn renamed(&mut self, renames: &crate::names::Renames) {
        if let Some(under) = &mut self.under {
            under.renamed(renames);
        }
    }

    pub fn answered(&mut self, whom: Option<&Label>, result: Result<Reply, Failure>) {
        self.waiting = false;
        self.focused = false;
        match result {
            Ok(Reply::Invited { code, expires }) => {
                self.made = Some(Made {
                    whom: invited(whom),
                    code,
                    expires,
                });
            }
            Ok(_) => self.failure = Some(murmur_client::ClientError::Malformed.failure()),
            Err(failure) => self.failure = Some(failure),
        }
    }

    /// The names, or what is wrong with them.
    fn names(&self) -> Result<(Option<Label>, Option<Label>), String> {
        if !self.is_human {
            return Ok((None, None));
        }
        let read = |typed: &str| check_name(Named::Human, typed).map_err(|error| error.hint());
        let own = self.is_unnamed.then(|| read(&self.own)).transpose()?;
        Ok((Some(read(&self.name)?), own))
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if let Some(made) = &self.made {
            let status = app.model.status.as_ref();
            let room = status.and_then(|status| status.room.as_ref());
            return show_code(ui, made, room);
        }
        let title = match self.is_human {
            true => "Invite somebody to this room",
            false => "Invite another machine of yours",
        };
        if super::title(ui, title) {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        if self.is_human {
            // The fields and buttons stay in view on a small window.
            let space = (ui.available_height() - 270.0).max(110.0);
            ScrollArea::vertical()
                .max_height(space)
                .show(ui, people::trust);
            ui.add_space(4.0);
            let field = Field::new("human name", "Their name, such as ann");
            let field = field.show(ui, &mut self.name);
            focus_once(&mut self.focused, &field);
            if self.is_unnamed {
                Field::new("own name", "Your name, as they will see it").show(ui, &mut self.own);
            }
            let field = Field::new(("pin", "room"), "Murmur password").secret();
            field.show(ui, &mut self.password);
        } else {
            kit::note(
                ui,
                "It takes part in this room as yours, and gets neither your murmur password \
                 nor access to your other rooms.",
            );
        }
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let names = self.names();
        let missing = match &names {
            _ if self.waiting => Some("Working on it"),
            _ if self.is_human && self.name.trim().is_empty() => Some("Enter their name first"),
            _ if self.is_human && self.is_unnamed && self.own.trim().is_empty() => {
                Some("Enter your name first")
            }
            Err(reason) => Some(reason.as_str()),
            Ok(_) if self.is_human && self.password.is_empty() => {
                Some("Enter your murmur password first")
            }
            Ok(_) => None,
        };
        if let Err(reason) = &names
            && missing == Some(reason.as_str())
        {
            kit::text(ui, reason, theme::regular(theme::SMALL), Some(Tone::Warn));
        }
        let blocked = app.model.blocked().or(missing);
        let (pressed, next) = super::buttons(ui, "Create invitation", blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok((human, owner)) = names
        {
            let password = Secret(std::mem::take(&mut self.password));
            self.failure = None;
            let request = Request::Invite {
                human: human.clone(),
                owner,
                password: self.is_human.then_some(password),
            };
            self.waiting = app.act(Action::Invite(human), request);
        }
        next
    }
}

fn show_code(ui: &mut Ui, made: &Made, room: Option<&Label>) -> Next {
    if super::title(ui, &format!("Invitation for {}", made.whom)) {
        return Next::Close;
    }
    kit::note(
        ui,
        format!(
            "It works once, until {}, and only while this machine is online. Send it in a way \
             that nobody else can read.",
            text::exact(made.expires)
        ),
    );
    kit::well(ui, |ui| {
        let color = Palette::of(ui).text;
        let code = RichText::new(&made.code.0).color(color).monospace();
        ui.add(Text::new(code).wrap().selectable(true));
    });
    let copy = Button::new("Copy the invitation").icon(icons::COPY);
    if ui.add(copy.primary()).clicked() {
        ui.ctx().copy_text(made.code.0.clone());
    }
    kit::note(
        ui,
        "Connect the other computer to the same Tailscale or Headscale network. Install murmur \
         there. Then run `murmur accept`. It asks for this code. murmur does not show the \
         code again.",
    );
    if let Some(room) = room {
        kit::note(
            ui,
            format!(
                "Then, in each Claude session there that should work here, type `/murmur in \
                 {room}`. Those agents appear here, and work in the room from then on."
            ),
        );
    }
    Next::Stay
}
