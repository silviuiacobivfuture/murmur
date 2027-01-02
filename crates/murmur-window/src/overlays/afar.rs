//! What is typed to set a machine, here or from another one: names, passwords, numbers.
//! It is held only while this is open.

use eframe::egui::{Id, Key, Ui};
use murmur_core::Label;
use murmur_proto::{
    ArrangeAsk, ControlAsk, DefaultsAsk, Failure, FileLimits, FirstPin, Limits, LocalAsk, LocalKey,
    NetChange, Request, Secret, SshAsk,
};

use super::{Next, afar_keys, failure_lines, focus_once, room::SHORTEST};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field},
    machines::afar::Change,
    manage::Kept,
    text,
    theme::{self, Tone},
};

const GB: f64 = 1e9;
const MB: f64 = 1e6;

pub enum What {
    /// Whether there is a default password for it.
    NewRoom(bool),
    /// Its ID and name.
    RenameRoom(String, Label),
    /// Into the room with this ID and name.
    Bring(String, Label),
    /// Whether one is set.
    Default(Kept, bool),
    RemoveDefault(Kept),
    History(Limits),
    Files(FileLimits),
    Terminal,
    /// Those of now. Empty if none are set up.
    Keys(Vec<LocalKey>),
    /// The port of its SSH server as murmur knows it.
    Port(u16),
    Net(Label),
}

pub struct AfarEdit {
    pub(super) machine: Label,
    /// Here the password of this machine counts, and not that of the room.
    pub(super) is_this: bool,
    pub(super) what: What,
    values: [String; 4],
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
    /// Something was typed, so what is still wrong is said.
    typed: bool,
}

/// The fields whose earlier texts must be forgotten.
pub fn secrets() -> [Id; 3] {
    [0, 1, 2].map(|index| Id::unique(("field", ("afar", index))))
}

enum Ready {
    Do(Box<Request>, Option<String>, Option<Secret>, &'static str),
    Bring(Label),
    Port(u16),
}

impl AfarEdit {
    pub fn new(machine: Label, is_this: bool, what: What) -> Self {
        let number = |limit: Option<u32>| limit.map_or(String::new(), |one| one.to_string());
        let mut values: [String; 4] = Default::default();
        match &what {
            What::RenameRoom(_, name) => values[0] = name.to_string(),
            What::Bring(..) => values[0] = machine.to_string(),
            What::History(old) => {
                (values[0], values[1]) = (number(old.messages), number(old.clips));
            }
            What::Files(old) => {
                values[0] = text::short_number(old.space as f64 / GB);
                values[1] = text::short_number(old.automatic as f64 / MB);
            }
            What::Keys(old) => values = afar_keys::now(old),
            What::Port(old) => values[0] = old.to_string(),
            _ => {}
        }
        Self {
            machine,
            is_this,
            what,
            values,
            failure: None,
            waiting: false,
            focused: false,
            typed: false,
        }
    }

    /// Whether it changes this machine.
    pub fn is_for(&self, machine: &Label) -> bool {
        self.machine == *machine
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.failure, self.waiting) = (Some(failure), false);
    }

    /// What is sent, or what is still missing.
    fn ready(&self) -> Result<Ready, String> {
        let [first, second, third, _] = &self.values;
        let named = |text: &str| {
            let name = text.trim().parse::<Label>();
            name.map_err(|_| "Enter a name of small letters, digits and “-”".to_owned())
        };
        let kept = |kept: &Kept, new: Option<Secret>, current: &str| {
            let current = (!current.is_empty()).then(|| Secret(current.to_owned()));
            let (own, afar) = match self.is_this {
                true => (current, None),
                false => (None, current),
            };
            let ask = match kept {
                Kept::Password => DefaultsAsk::Password { new, current: own },
                Kept::Pin => DefaultsAsk::Pin { new, current: own },
            };
            Ready::Do(
                Box::new(Request::Defaults(ask)),
                None,
                afar,
                "Defaults changed",
            )
        };
        Ok(match &self.what {
            What::NewRoom(has_default) => {
                let is_empty = second.is_empty() && *has_default;
                if !is_empty && second.chars().count() < SHORTEST {
                    return Err(format!("The password needs at least {SHORTEST} characters"));
                }
                let request = Request::CreateRoom {
                    room: named(first)?,
                    machine: self.machine.clone(),
                    password: (!is_empty).then(|| Secret(second.clone())),
                    another: true,
                    pin: match third.is_empty() {
                        true => FirstPin::None,
                        false => FirstPin::New(Secret(third.clone())),
                    },
                };
                Ready::Do(Box::new(request), None, None, "Room created")
            }
            What::RenameRoom(id, old) => {
                let name = named(first)?;
                if name == *old {
                    return Err("Nothing was changed".into());
                }
                let request = Request::Arrange(ArrangeAsk::RenameRoom { name });
                Ready::Do(Box::new(request), Some(id.clone()), None, "Room renamed")
            }
            What::Bring(..) => {
                let name = named(first)?;
                if second.is_empty() {
                    return Err("Enter the password first".into());
                }
                Ready::Bring(name)
            }
            What::Default(of, is_set) => {
                let word = of.word();
                if first.is_empty() {
                    return Err(format!("Enter the new default {word}"));
                }
                if *of == Kept::Password && first.chars().count() < SHORTEST {
                    return Err(format!("At least {SHORTEST} characters"));
                }
                if first != second {
                    return Err(format!("The two {word}s differ"));
                }
                if *is_set && third.is_empty() {
                    return Err("Enter the last field first".into());
                }
                kept(of, Some(Secret(first.clone())), third)
            }
            What::RemoveDefault(of) => {
                if first.is_empty() {
                    return Err("Enter it first".into());
                }
                kept(of, None, first)
            }
            What::History(old) => {
                let number = |text: &str| match text.trim() {
                    "" => Ok(None),
                    text => text.parse().map(Some),
                };
                let whole = |_| "Enter whole numbers".to_owned();
                let limits = Limits {
                    messages: number(first).map_err(whole)?,
                    clips: number(second).map_err(whole)?,
                    bytes: old.bytes,
                };
                if limits == *old {
                    return Err("Nothing was changed".into());
                }
                Ready::Do(
                    Box::new(Request::SetLimits { limits }),
                    None,
                    None,
                    "Limits changed",
                )
            }
            What::Files(old) => {
                let number = |text: &str, unit: f64| {
                    let number = text.trim().parse::<f64>().ok();
                    let number = number.filter(|one| one.is_finite() && *one >= 0.0);
                    number.map(|one| (one * unit).round() as u64)
                };
                let numbers = number(first, GB).zip(number(second, MB));
                let (space, automatic) = numbers.ok_or("Enter two numbers")?;
                let limits = FileLimits { space, automatic };
                if limits == *old {
                    return Err("Nothing was changed".into());
                }
                let request = Request::SetFileLimits { limits };
                Ready::Do(Box::new(request), None, None, "Limits changed")
            }
            What::Terminal => {
                let program = Some(first.trim().to_owned()).filter(|one| !one.is_empty());
                let request = Request::Local(LocalAsk::Terminal { program });
                Ready::Do(Box::new(request), None, None, "Program changed")
            }
            What::Port(old) => match first.trim().parse::<u16>() {
                Ok(port) if port == *old => return Err("Nothing was changed".into()),
                Ok(port) if port > 0 => Ready::Port(port),
                _ => return Err("A port is a number from 1 to 65535".into()),
            },
            What::Keys(old) => {
                let request = afar_keys::ready(&self.values, old)?;
                Ready::Do(Box::new(request), None, None, "Hotkeys changed")
            }
            What::Net(net) => {
                if self.is_this && first.is_empty() {
                    return Err("Enter your murmur password first".into());
                }
                let request = Request::ChangeNets {
                    change: NetChange::Use { net: net.clone() },
                    password: Secret(first.clone()),
                };
                Ready::Do(Box::new(request), None, None, "Network changed")
            }
        })
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, about) = self.title();
        if super::title(ui, &title) {
            return Next::Close;
        }
        kit::note(ui, about);
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        self.focused &= !enter;
        let fields = self.fields();
        let has_fields = !fields.is_empty();
        for (index, ((label, is_secret), value)) in fields.iter().zip(&mut self.values).enumerate()
        {
            kit::text(ui, label.as_str(), theme::medium(theme::BODY), None);
            let field = Field::new(("afar", index), label);
            let field = if *is_secret { field.secret() } else { field };
            let field = field.show(ui, value);
            self.typed |= field.changed();
            if index == 0 {
                focus_once(&mut self.focused, &field);
            }
        }
        if let Some(failure) = &self.failure {
            failure_lines(ui, failure);
        }
        let ready = self.ready();
        let missing = ready.as_ref().err().map(String::as_str);
        // Said where it is typed, since a button that is off says it only to a pointer.
        if let Some(missing) = missing.filter(|_| self.typed) {
            kit::text(ui, missing, theme::regular(theme::SMALL), Some(Tone::Warn));
        }
        let missing = self.waiting.then_some("Asking the machine").or(missing);
        let blocked = app.model.blocked().or(missing);
        ui.add_space(4.0);
        let mut next = Next::Stay;
        let mut yes = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let change = Button::new(self.yes()).primary().blocked(blocked);
                yes = ui.add(change).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
            });
        });
        let is_yes = yes || enter && has_fields;
        if is_yes
            && blocked.is_none()
            && next == Next::Stay
            && let Ok(ready) = ready
        {
            self.failure = None;
            self.waiting = self.send(app, ready);
        }
        next
    }

    fn yes(&self) -> &'static str {
        match self.what {
            What::NewRoom(_) => "Create",
            What::RenameRoom(..) => "Rename",
            What::Bring(..) => "Add",
            What::RemoveDefault(_) => "Remove",
            What::Net(_) => "Move",
            _ => "Change",
        }
    }

    fn send(&self, app: &mut App, ready: Ready) -> bool {
        match ready {
            Ready::Do(request, room, password, done) => {
                let change = Change {
                    machine: self.machine.clone(),
                    room,
                    request: *request,
                    done,
                };
                // This sheet said already what a move to another net means.
                let is_sure = matches!(self.what, What::Net(_));
                app.set_with(change, is_sure, password)
            }
            // It goes with the yes that is there already.
            Ready::Port(port) => {
                let action = Action::Afar {
                    machine: self.machine.clone(),
                    done: "Port changed",
                    again: None,
                };
                let ask = SshAsk::Allow {
                    machine: self.machine.clone(),
                    allowed: true,
                    port: Some(port),
                    before: None,
                    password: None,
                };
                app.act(action, Request::Ssh(ask))
            }
            Ready::Bring(name) => {
                let What::Bring(into, _) = &self.what else {
                    return false;
                };
                let ask = ControlAsk::Bring {
                    machine: self.machine.clone(),
                    into: into.clone(),
                    name: Some(name),
                    password: Secret(self.values[1].clone()),
                };
                let action = Action::Afar {
                    machine: self.machine.clone(),
                    done: "Added to the room",
                    again: None,
                };
                app.act(action, Request::Control(ask))
            }
        }
    }
}
