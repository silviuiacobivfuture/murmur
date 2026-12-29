//! Creates and joins rooms, and changes the password of the shown one.

use eframe::egui::{Id, Key, ScrollArea, Ui};
use murmur_core::{Label, NameCheck, NameProblem, Named};
use murmur_proto::{Failure, FoundRoom, Request, Secret, Status};

use super::{Next, Overlay, accept::Accept, address::through};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Checked, Refused, Row, row},
    manage::Manage,
    theme::{self, Tone},
};

/// The daemon asks for as many characters.
const SHORTEST: usize = 10;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum What {
    Create,
    Join,
    Password,
}

pub struct RoomEdit {
    what: What,
    name: String,
    machine: String,
    current: String,
    password: String,
    repeated: String,
    address: String,
    /// `None` while murmur looks for them.
    found: Option<Vec<FoundRoom>>,
    chosen: usize,
    asked: bool,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

/// What was typed, once nothing is missing.
struct Ready {
    manage: Manage,
    request: Request,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 3] {
    ["current", "password", "repeated"]
        .map(|name| Id::unique(("field", Id::unique(("checked", ("room edit", name))))))
}

fn plain(what: &str) -> Refused {
    Refused {
        what: what.into(),
        why: String::new(),
        instead: None,
    }
}

impl RoomEdit {
    pub fn new(what: What, status: Option<&Status>) -> Self {
        let machines = status.map_or(&[][..], |status| &status.machines);
        let this = machines.iter().find(|machine| machine.is_this);
        Self {
            what,
            name: String::new(),
            machine: this.map_or_else(String::new, |machine| machine.name.to_string()),
            current: String::new(),
            password: String::new(),
            repeated: String::new(),
            address: String::new(),
            found: None,
            chosen: 0,
            asked: false,
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    /// Those that this machine is not in yet.
    pub fn found(&mut self, mut rooms: Vec<FoundRoom>, status: Option<&Status>) {
        let known = status.map_or(&[][..], |status| &status.rooms);
        let hex = |id: &[u8]| {
            id.iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        };
        rooms.retain(|room| !known.iter().any(|one| one.id == hex(&room.id)));
        self.found = Some(rooms);
        self.chosen = 0;
    }

    pub fn refused(&mut self, manage: &Manage, failure: Failure) {
        if *manage == Manage::Find {
            self.found = Some(Vec::new());
        }
        self.failure = Some(failure);
        self.waiting = false;
        self.focused = false;
    }

    fn name_check<'a>(&'a self, app: &App, taken: &'a mut Vec<Label>) -> NameCheck<'a> {
        taken.extend(app.rooms().iter().map(|room| room.name.clone()));
        NameCheck::new(Named::Room).taken(taken)
    }

    /// What would be sent, or the first thing that is wrong or missing.
    fn check(&self, app: &App) -> Result<Ready, String> {
        if self.waiting {
            return Err("Working on it".into());
        }
        let mut taken = Vec::new();
        let names = self.name_check(app, &mut taken);
        let machine = || {
            let machine = NameCheck::new(Named::Machine).check(&self.machine);
            machine.map_err(|error| error.to_string())
        };
        let password = Secret(self.password.clone());
        let check_new = || {
            if self.password.chars().count() < SHORTEST {
                return Err(format!("At least {SHORTEST} characters"));
            }
            match self.password == self.repeated {
                true => Ok(()),
                false => Err("The two passwords differ".into()),
            }
        };
        match self.what {
            What::Create => {
                let room = names.check(&self.name).map_err(|error| error.to_string())?;
                let machine = machine()?;
                check_new()?;
                Ok(Ready {
                    manage: Manage::Create(room.clone()),
                    request: Request::CreateRoom {
                        room,
                        machine,
                        password,
                        another: true,
                    },
                })
            }
            What::Join => {
                let chosen = self.found.iter().flatten().nth(self.chosen);
                let typed = self.address.trim();
                let (through, room) = match typed.is_empty() {
                    true => (chosen.map(|room| room.address), chosen.map(|room| room.id)),
                    false => (through(typed), None),
                };
                let through = through.ok_or("Choose a room or type an address")?;
                let machine = machine()?;
                if self.password.is_empty() {
                    return Err("Enter the room password".into());
                }
                Ok(Ready {
                    manage: Manage::Join,
                    request: Request::Join {
                        through,
                        machine,
                        password,
                        room,
                        another: true,
                    },
                })
            }
            What::Password => {
                check_new()?;
                let current = Some(self.current.clone()).filter(|current| !current.is_empty());
                Ok(Ready {
                    manage: Manage::Password,
                    request: Request::ChangePassword {
                        password,
                        current: current.map(Secret),
                    },
                })
            }
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, label) = match self.what {
            What::Create => ("New room", "Create"),
            What::Join => ("Join a room", "Join"),
            What::Password => ("Change the password", "Change password"),
        };
        if self.what == What::Join && !std::mem::replace(&mut self.asked, true) {
            app.act(Manage::Find.into(), Request::FindRooms);
        }
        if super::title(ui, title) {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        let below = 32.0 + theme::control(ui) + 24.0;
        let is_whole = theme::is_small(ui);
        ScrollArea::vertical()
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, !is_whole])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                self.fields(app, ui);
            });
        kit::line(ui, 20.0, |ui| {
            kit::icon(ui, icons::DESKTOP, theme::ICON, Tone::Plain);
            let on = app.this_machine_name();
            let words = match self.waiting {
                true => "Working on it. This can take half a minute.".into(),
                false => format!("This is done on {on}."),
            };
            kit::text(ui, words, theme::regular(theme::BODY), Some(Tone::Plain));
        });
        let checked = self.check(app);
        let missing = checked.as_ref().err().map(String::as_str);
        let blocked = app.model.blocked().or(missing);
        let mut next = Next::Stay;
        let mut pressed = false;
        let takes_code = self.what == What::Join;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(label).primary().blocked(blocked);
                pressed = ui.add(button).clicked();
                let invited = Button::new("I have an invitation");
                if takes_code && ui.add(invited).clicked() {
                    let accept = Accept::new(app.model.status.as_deref());
                    app.overlay = Some(Overlay::Accept(accept));
                    next = Next::Close;
                }
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
            });
        });
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok(ready) = checked
        {
            self.failure = None;
            for secret in [&mut self.current, &mut self.password, &mut self.repeated] {
                secret.clear();
            }
            self.waiting = app.act(ready.manage.into(), ready.request);
        }
        next
    }

    fn fields(&mut self, app: &App, ui: &mut Ui) {
        let is_new = self.what != What::Join;
        let mut first = None;
        if self.what == What::Create {
            let mut taken = Vec::new();
            let refused = self.name_check(app, &mut taken).check(&self.name).err();
            let refused = refused.filter(|error| error.problem != NameProblem::Empty);
            let refused = refused.as_ref().map(Refused::from);
            let field = Checked::new(("room edit", "name"), "Name of the room")
                .hint("home")
                .help(Some("Such as home, or the name of a client."))
                .refused(refused.as_ref())
                .show(ui, &mut self.name);
            first = Some(field);
        }
        if self.what == What::Join {
            self.rooms(ui);
            let typed = self.address.trim();
            let wrong = (!typed.is_empty() && through(typed).is_none()).then(|| Refused {
                what: "This is no address".into(),
                why: "It looks like 100.64.0.7. `tailscale ip` on that machine shows it.".into(),
                instead: None,
            });
            Checked::new(
                ("room edit", "address"),
                "Or the address of a machine that is in it",
            )
            .hint("100.64.0.7")
            .refused(wrong.as_ref())
            .show(ui, &mut self.address);
        }
        let status = app.model.status.as_deref();
        if self.what == What::Password && !status.is_some_and(|status| status.pin_set) {
            let help = "If you forgot it, leave this empty. A PIN can then not be set with the \
                        new one.";
            let field = Checked::new(("room edit", "current"), "Password until now")
                .help(Some(help))
                .secret()
                .show(ui, &mut self.current);
            first = Some(field);
        }
        if self.what != What::Password {
            let label = format!("Name of {} in that room", app.this_machine_name());
            let refused = NameCheck::new(Named::Machine).check(&self.machine).err();
            let refused = refused.filter(|error| error.problem != NameProblem::Empty);
            let refused = refused.as_ref().map(Refused::from);
            Checked::new(("room edit", "machine"), &label)
                .refused(refused.as_ref())
                .show(ui, &mut self.machine);
        }
        let label = match is_new {
            true => "New password",
            false => "Password of the room",
        };
        let help = format!(
            "At least {SHORTEST} characters. Your other machines join with it, and murmur cannot \
             show it again."
        );
        let count = self.password.chars().count();
        let short = (is_new && count > 0 && count < SHORTEST)
            .then(|| plain(&format!("At least {SHORTEST} characters")));
        let field = Checked::new(("room edit", "password"), label)
            .help(is_new.then_some(help.as_str()))
            .refused(short.as_ref())
            .secret()
            .show(ui, &mut self.password);
        let first = first.unwrap_or(field);
        if is_new {
            let differ = !self.repeated.is_empty() && self.repeated != self.password;
            let differ = differ.then(|| plain("The two passwords differ"));
            Checked::new(("room edit", "repeated"), "The same again")
                .refused(differ.as_ref())
                .secret()
                .show(ui, &mut self.repeated);
        }
        if self.what == What::Password {
            kit::note(ui, "Machines that are in the room stay in it.");
        }
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        super::focus_once(&mut self.focused, &first);
    }

    fn rooms(&mut self, ui: &mut Ui) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let Some(found) = &self.found else {
                kit::faint(ui, "Looking on your other machines");
                return;
            };
            if found.is_empty() {
                kit::note(
                    ui,
                    "No other room was found. The machine it is on has to be on, and in the same \
                     tailnet.",
                );
            }
            for (index, room) in found.iter().enumerate() {
                let is_chosen = self.address.trim().is_empty() && index == self.chosen;
                let line = Row {
                    id: Id::unique(("found room", room.id)),
                    height: 44.0,
                    selected: is_chosen,
                    bleed: 0.0,
                    name: &format!("{} on {}", room.name, room.machine),
                };
                let pressed = row(ui, &line, |ui| {
                    kit::icon(ui, icons::STACK, theme::ICON_LIST, Tone::Plain);
                    kit::text(ui, room.name.as_str(), theme::medium(theme::BODY), None);
                    kit::faint(ui, format!("on {}", room.machine));
                });
                if pressed.clicked() {
                    self.chosen = index;
                    self.address.clear();
                }
            }
            let again = Button::new("Look again").icon(icons::ARROWS_CLOCKWISE);
            if ui.add(again.bare().small()).clicked() {
                (self.asked, self.found, self.failure) = (false, None, None);
            }
        });
    }
}
