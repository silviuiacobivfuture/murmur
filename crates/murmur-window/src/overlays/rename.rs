//! Gives something another name, with the rules for names while it is typed.

use eframe::egui::{Key, Ui};
use murmur_core::{Address, Label, MachineId, NameCheck, NameProblem, Named};
use murmur_proto::{
    AgentInfo, ArrangeAsk, MachineInfo, Request, TeamAsk, TeamInfo, TeamPatch, TemplateFrom,
};

use super::{Next, focus_once};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{Button, Checked, Refused},
    manage::Manage,
};

/// The name of a machine or team can change while this is open.
enum What {
    Machine(MachineId),
    Agent(MachineId, Label),
    Team(Label),
    /// A new template with the texts of this team.
    Template(Label),
}

pub struct Rename {
    what: What,
    name: String,
    focused: bool,
}

/// What it is about, as things are now.
struct About {
    title: String,
    kind: Named,
    now: Option<Label>,
    taken: Vec<Label>,
    leads: bool,
    help: String,
}

impl Rename {
    fn of(what: What, name: &str) -> Self {
        Self {
            what,
            name: name.into(),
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

    pub fn team(team: &TeamInfo) -> Self {
        Self::of(What::Team(team.name.clone()), team.name.as_str())
    }

    pub fn template(team: &TeamInfo) -> Self {
        Self::of(What::Template(team.name.clone()), "")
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
                    help: format!(
                        "Others then write to {typed}@{on}. Conversation, teams and settings \
                         stay.{late}"
                    ),
                }
            }
            What::Team(team) => {
                status.teams.iter().find(|one| one.name == *team)?;
                About {
                    title: format!("Rename @{team}"),
                    kind: Named::Team,
                    now: Some(team.clone()),
                    taken: status.teams.iter().map(|one| one.name.clone()).collect(),
                    leads: false,
                    help: format!("Agents then write to @{typed}."),
                }
            }
            What::Template(_) => {
                let known = app.loaded.templates().iter();
                About {
                    title: "Save as a template".into(),
                    kind: Named::Template,
                    now: None,
                    taken: known.map(|one| one.template.name.clone()).collect(),
                    leads: false,
                    help: "No agent, project or approval is kept in it.".into(),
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
            What::Template(_) => "Name",
            _ => "New name",
        };
        let field = Checked::new("new name", label)
            .help(Some(&about.help))
            .refused(refused.as_ref())
            .show(ui, &mut self.name);
        // Enter takes the focus away, also when the name is refused.
        self.focused &= !enter;
        focus_once(&mut self.focused, &field);
        let blocked = app.model.blocked();
        if let What::Agent(id, agent) = &self.what {
            let own = Button::new("Use the Claude's name")
                .icon(icons::ARROW_BEND_UP_LEFT)
                .bare()
                .small();
            if ui.add(own.blocked(blocked)).clicked() {
                rename_agent(app, *id, agent, None);
                return Next::Close;
            }
        }
        let button = match self.what {
            What::Template(_) => "Save",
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
            self.save(app, name);
            return Next::Close;
        }
        next
    }

    fn save(&self, app: &mut App, name: Label) {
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
            What::Agent(id, agent) => rename_agent(app, *id, agent, Some(name)),
            What::Team(team) => {
                let patch = TeamPatch {
                    name: Some(name),
                    ..TeamPatch::default()
                };
                app.patch_team(team, patch);
            }
            What::Template(team) => {
                let from = TemplateFrom::Team {
                    team: team.clone(),
                    name: name.clone(),
                    about: format!("Like @{team}"),
                };
                let replace = false;
                let request = Request::Team(TeamAsk::SaveTemplate { from, replace });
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

/// `None` is the name that its Claude has.
fn rename_agent(app: &mut App, machine: MachineId, agent: &Label, name: Option<Label>) {
    let Some(machine) = app.model.machine(machine) else {
        return;
    };
    let agent = address(machine, agent);
    let to = name.as_ref();
    let action = Manage::Rename {
        from: agent.to_string(),
        to: to.map_or_else(|| "its Claude's name".into(), Label::to_string),
        late: (!machine.online).then(|| machine.name.clone()),
    };
    let request = Request::Arrange(ArrangeAsk::RenameAgent { agent, name });
    app.act(action.into(), request);
}
