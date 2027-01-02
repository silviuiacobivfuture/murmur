//! Gives something another name, with the rules for names while it is typed.

use eframe::egui::{Key, Ui};
use murmur_core::{Address, Label, MachineId, NameCheck, NameProblem, Named};
use murmur_proto::{AgentInfo, ArrangeAsk, MachineInfo, Request, RoomAsk, TemplateFrom};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    kit::{Checked, Refused},
    manage::Manage,
};

/// The name of a machine can change while this is open.
enum What {
    Machine(MachineId),
    Agent(MachineId, Label),
    /// A new template with the texts of the shown room.
    Template,
}

pub struct Rename {
    what: What,
    name: String,
    /// What a new template is for.
    about: String,
    focused: bool,
}

/// What it is about, as things are now.
struct About {
    title: String,
    kind: Named,
    now: Option<Label>,
    taken: Vec<Label>,
    leads: bool,
    /// The Human's own template with this name, which the new one replaces.
    replaces: bool,
    help: String,
}

impl Rename {
    fn of(what: What, name: &str) -> Self {
        Self {
            what,
            name: name.into(),
            about: String::new(),
            focused: false,
        }
    }

    pub fn new(machine: &MachineInfo) -> Self {
        Self::of(What::Machine(machine.id), machine.name.as_str())
    }

    pub fn agent(machine: &MachineInfo, agent: &AgentInfo) -> Self {
        let what = What::Agent(machine.id, agent.name.clone());
        Self::of(what, agent.name.as_str())
    }

    pub fn template() -> Self {
        Self::of(What::Template, "")
    }

    /// `None` if it is not there any more.
    fn about(&self, app: &App) -> Option<About> {
        let status = app.model.status.as_ref()?;
        let typed = match self.name.trim() {
            "" => "NAME",
            typed => typed,
        };
        Some(match &self.what {
            What::Machine(id) => {
                let machine = app.model.machine(*id)?;
                About {
                    title: format!("Rename {}", machine.name),
                    kind: Named::Machine,
                    now: Some(machine.name.clone()),
                    taken: status.machines.iter().map(|m| m.name.clone()).collect(),
                    leads: false,
                    replaces: false,
                    help: format!("Its agents become agent@{typed}"),
                }
            }
            What::Agent(id, agent) => {
                let machine = app.model.machine(*id)?;
                let address = address(machine, agent);
                app.model.agent(&address)?;
                let on = &machine.name;
                let late = match machine.online {
                    true => String::new(),
                    false => format!(" It is renamed when {on} is back."),
                };
                About {
                    title: format!("Rename {address}"),
                    kind: Named::Agent,
                    now: Some(agent.clone()),
                    taken: machine.agents.iter().map(|a| a.name.clone()).collect(),
                    leads: app.model.is_lead(&address),
                    replaces: false,
                    help: format!(
                        "Others then write to {typed}@{on}. Conversation, roles and settings \
                         stay.{late}"
                    ),
                }
            }
            What::Template => {
                let known = app.loaded.templates().iter();
                let (fixed, own): (Vec<_>, Vec<_>) = known.partition(|one| one.built_in);
                let name = self.name.trim();
                let replaces = own.iter().any(|one| one.template.name.as_str() == name);
                About {
                    title: "Save as a template".into(),
                    kind: Named::Template,
                    now: None,
                    taken: fixed.iter().map(|one| one.template.name.clone()).collect(),
                    leads: false,
                    replaces,
                    help: match replaces {
                        true => {
                            format!("Your template {name} is lost. Rooms that began with it stay.")
                        }
                        false => "It has the texts, roles, limits and settings. No agent, \
                                  project, PIN, password or message is in it."
                            .into(),
                    },
                }
            }
        })
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let Some(about) = self.about(app) else {
            return Next::Close;
        };
        if super::title(ui, &about.title) {
            return Next::Close;
        }
        let enter = ui.input(|input| input.key_pressed(Key::Enter));
        let mut check = NameCheck::new(about.kind).taken(&about.taken);
        if let Some(now) = &about.now {
            check = check.now(now);
        }
        let checked = check.leads(about.leads).check(&self.name);
        let refused = checked.as_ref().err();
        let refused = refused
            .filter(|error| !matches!(error.problem, NameProblem::Same | NameProblem::Empty))
            .map(Refused::from);
        let label = match self.what {
            What::Template => "Name",
            _ => "New name",
        };
        let field = Checked::new("new name", label)
            .help(Some(&about.help))
            .refused(refused.as_ref())
            .show(ui, &mut self.name);
        if matches!(self.what, What::Template) {
            Checked::new("template about", "What is it for?")
                .help(Some("You can leave it empty."))
                .show(ui, &mut self.about);
        }
        // Enter takes the focus away, also when the name is refused.
        self.focused &= !enter;
        focus_once(&mut self.focused, &field);
        let blocked = app.model.blocked();
        let button = match self.what {
            What::Template if about.replaces => "Replace",
            What::Template => "Save",
            _ => "Rename",
        };
        let reason = checked.as_ref().err().map(ToString::to_string);
        let blocked = blocked.or(reason.as_deref());
        let (pressed, next) = super::buttons(ui, button, blocked);
        if (pressed || enter)
            && next == Next::Stay
            && blocked.is_none()
            && let Ok(name) = checked
        {
            self.save(app, name, about.replaces);
            return Next::Close;
        }
        next
    }

    fn save(&self, app: &mut App, name: Label, replace: bool) {
        match &self.what {
            What::Machine(id) => {
                let Some(from) = app.model.machine(*id).map(|m| m.name.clone()) else {
                    return;
                };
                let action = Action::RenameMachine {
                    from: from.clone(),
                    to: name.clone(),
                };
                let machine = from;
                app.act(action, Request::RenameMachine { machine, name });
            }
            What::Agent(id, agent) => rename_agent(app, *id, agent, name),
            What::Template => {
                let room = app.room_called(&app.here());
                let from = TemplateFrom::Room {
                    name: name.clone(),
                    about: match self.about.trim() {
                        "" => format!("Like {room}"),
                        about => about.to_owned(),
                    },
                };
                let request = Request::Room(RoomAsk::SaveTemplate { from, replace });
                app.act(Manage::SaveTemplate(name).into(), request);
            }
        }
    }
}

fn address(machine: &MachineInfo, agent: &Label) -> Address {
    Address {
        agent: agent.clone(),
        machine: machine.name.clone(),
    }
}

fn rename_agent(app: &mut App, machine: MachineId, agent: &Label, name: Label) {
    let Some(machine) = app.model.machine(machine) else {
        return;
    };
    let agent = address(machine, agent);
    let action = Manage::Rename {
        from: agent.to_string(),
        to: name.to_string(),
        late: (!machine.online).then(|| machine.name.clone()),
    };
    let request = Request::Arrange(ArrangeAsk::RenameAgent {
        agent,
        name: Some(name),
    });
    app.act(action.into(), request);
}
