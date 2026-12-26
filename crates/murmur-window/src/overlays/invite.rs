//! Invites another Human, or a further machine of one who was invited, and
//! shows the code. The session password is held only while this is open.

use eframe::egui::{Key, Label as Text, RichText, ScrollArea, Ui};
use murmur_core::{Diagnostic, Label};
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
        }
    }

    pub fn machine() -> Self {
        Self {
            is_human: false,
            ..Self::human(None)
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
        let read = |typed: &str| {
            let name = typed.trim().parse::<Label>();
            name.map_err(|error| error.why())
        };
        let own = self.is_unnamed.then(|| read(&self.own)).transpose()?;
        Ok((Some(read(&self.name)?), own))
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if let Some(made) = &self.made {
            let status = app.model.status.as_ref();
            let session = status.and_then(|status| status.session.as_ref());
            return show_code(ui, made, session);
        }
        let title = match self.is_human {
            true => "Invite somebody to this session",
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
            let room = (ui.available_height() - 270.0).max(110.0);
            ScrollArea::vertical()
                .max_height(room)
                .show(ui, people::trust);
            ui.add_space(4.0);
            let field = Field::new("human name", "Their name, such as ann");
            let field = field.show(ui, &mut self.name);
            focus_once(&mut self.focused, &field);
            if self.is_unnamed {
                Field::new("own name", "Your name, as they will see it").show(ui, &mut self.own);
            }
            let field = Field::new(("pin", "session"), "Session password").secret();
            field.show(ui, &mut self.password);
        } else {
            kit::note(
                ui,
                "It takes part in this session as yours, and gets neither the session password \
                 nor access to your other sessions.",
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
                Some("Enter the session password first")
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

fn show_code(ui: &mut Ui, made: &Made, session: Option<&Label>) -> Next {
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
    kit::well(ui, false).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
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
        "On the other computer, connected to the same Tailscale or Headscale network, install \
         murmur and run `murmur accept`. It asks for this code. It is not shown again.",
    );
    if let Some(session) = session {
        kit::note(
            ui,
            format!(
                "Then, in each Claude session there that should work here, type `/murmur in \
                 {session}`. Those agents appear here, and the owner of the session can put them \
                 into teams."
            ),
        );
    }
    Next::Stay
}
