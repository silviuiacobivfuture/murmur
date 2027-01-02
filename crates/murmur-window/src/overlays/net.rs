//! Changes a trusted net. Each change needs the murmur password, which is held
//! only while this is open.

use eframe::egui::{Key, Ui};
use murmur_core::{Label, Named, check_name};
use murmur_proto::{Failure, NetChange, NetId, Request, Secret};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{self, Button, Field},
    text,
    theme::{self, Tone},
};

/// What the Human chose in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit {
    /// The network this machine is on, by the name it has there.
    Add(String),
    /// A net that murmur found, also on another machine.
    Found(NetId),
    Rename(Label),
    Remove(Label),
    Move(Label),
    Use(Label),
    Allow {
        net: Label,
        machine: Label,
        allowed: bool,
    },
}

pub struct NetEdit {
    edit: Edit,
    name: String,
    password: String,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

impl NetEdit {
    pub fn new(edit: Edit) -> Self {
        let name = match &edit {
            Edit::Rename(net) => net.to_string(),
            _ => String::new(),
        };
        Self {
            edit,
            name,
            password: String::new(),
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

    /// Title, explanation and the button that does it.
    fn texts(&self) -> (String, String, &'static str) {
        match &self.edit {
            Edit::Add(tailnet) => (
                "Trust this net".into(),
                format!(
                    "This machine is on {tailnet}. The room can move to it once it is trusted."
                ),
                "Trust",
            ),
            Edit::Found(net) => (
                format!("Add the net {}", text::one_line(&net.tailnet, 60)),
                "Give it a name. It counts for all your rooms and machines.".into(),
                "Add",
            ),
            Edit::Rename(net) => (format!("Rename the net {net}"), String::new(), "Rename"),
            Edit::Remove(net) => (
                format!("Stop trusting {net}?"),
                "The room can then not move there, and murmur forgets which machines may work \
                 on it. The login in Tailscale stays."
                    .into(),
                "Stop trusting",
            ),
            Edit::Move(net) => (
                format!("Move the room to {net}?"),
                "Every machine then has to switch to that net itself. Machines on other nets \
                 cannot reach each other."
                    .into(),
                "Move room",
            ),
            Edit::Use(net) => (
                format!("Switch this machine to {net}?"),
                "Everything that uses the current network is cut off here: SSH, remote desktop \
                 and murmur's page on your phone."
                    .into(),
                "Switch",
            ),
            Edit::Allow {
                net,
                machine,
                allowed: true,
            } => (
                format!("Let {machine} work on {net}?"),
                "The other machines then connect to it there.".into(),
                "Allow",
            ),
            Edit::Allow { net, machine, .. } => (
                format!("Take {machine} off {net}?"),
                "While the room is on that net, no machine connects to it.".into(),
                "Take off",
            ),
        }
    }

    /// The change, or what is still missing.
    fn change(&self) -> Result<NetChange, String> {
        let name = || check_name(Named::Net, &self.name).map_err(|error| error.hint());
        Ok(match self.edit.clone() {
            Edit::Add(_) => NetChange::Add { name: name()? },
            Edit::Found(net) => NetChange::AddFound { net, name: name()? },
            Edit::Rename(net) => NetChange::Rename { net, name: name()? },
            Edit::Remove(net) => NetChange::Remove { net },
            Edit::Move(net) => NetChange::Move { net },
            Edit::Use(net) => NetChange::Use { net },
            Edit::Allow {
                net,
                machine,
                allowed,
            } => NetChange::Allow {
                net,
                machine,
                allowed,
            },
        })
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, about, label) = self.texts();
        if super::title(ui, &title) {
            return Next::Close;
        }
        if !about.is_empty() {
            kit::note(ui, about);
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        // Enter takes the focus away, also when something is still missing.
        self.focused &= !enter;
        if matches!(self.edit, Edit::Add(_) | Edit::Found(_) | Edit::Rename(_)) {
            let field = Field::new("net name", "Name, such as home").show(ui, &mut self.name);
            focus_once(&mut self.focused, &field);
        }
        let field = Field::new(("pin", "room"), "Murmur password").secret();
        let field = field.show(ui, &mut self.password);
        focus_once(&mut self.focused, &field);
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
        }
        let change = self.change();
        let missing = match &change {
            _ if self.waiting => Some("Working on it"),
            Err(reason) => Some(reason.as_str()),
            Ok(_) if self.password.is_empty() => Some("Enter your murmur password first"),
            Ok(_) => None,
        };
        if self.waiting {
            let text = "This can take half a minute";
            kit::text(ui, text, theme::regular(theme::SMALL), Some(Tone::Plain));
        }
        ui.add_space(4.0);
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let blocked = app.model.blocked().or(missing);
                let button = Button::new(label).primary().blocked(blocked);
                let go = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                } else if (go || enter)
                    && blocked.is_none()
                    && let Ok(change) = &change
                {
                    let password = Secret(std::mem::take(&mut self.password));
                    self.failure = None;
                    let change = change.clone();
                    let request = Request::ChangeNets {
                        change: change.clone(),
                        password,
                    };
                    self.waiting = app.act(Action::Net(change), request);
                }
            });
        });
        next
    }
}
