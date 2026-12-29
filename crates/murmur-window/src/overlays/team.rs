//! Creates a team or adds agents to one.

use std::collections::BTreeSet;

use eframe::egui::{Id, Key, Modifiers, ScrollArea, Ui};
use murmur_core::{Address, Label, Named, check_name};
use murmur_proto::{Request, Sender, TeamAsk, TeamRole};

use super::{Next, focus_once};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field, Row, Select, row},
    manage::Manage,
    names::Renames,
    people, text,
    theme::{self, Tone},
    views::{
        joining,
        team_page::{SELECT, setting},
    },
};

pub struct TeamEdit {
    /// `None` while creating a team.
    team: Option<Label>,
    name: String,
    filter: String,
    chosen: Vec<Address>,
    /// What a new team begins with.
    template: Option<Label>,
    focused: bool,
}

impl TeamEdit {
    pub fn new(team: Option<Label>) -> Self {
        Self {
            team,
            name: String::new(),
            filter: String::new(),
            chosen: Vec::new(),
            template: None,
            focused: false,
        }
    }

    /// A new team, called as the template if no other one is.
    pub fn from_template(template: Label, app: &App) -> Self {
        let mut teams = app.model.status.iter().flat_map(|status| &status.teams);
        let is_taken = teams.any(|team| team.name == template);
        Self {
            name: if is_taken {
                String::new()
            } else {
                template.to_string()
            },
            template: Some(template),
            ..Self::new(None)
        }
    }

    pub fn renamed(&mut self, renames: &Renames) {
        for address in &mut self.chosen {
            *address = renames.address(address);
        }
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let title = match &self.team {
            Some(team) => format!("Add agents to @{team}"),
            None => "New team".into(),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let submit = ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        let name = self.name(app, ui);
        if self.team.is_none() {
            self.start_from(app, ui);
        }
        let filter = Field::new("team filter", "Find agents")
            .icon(icons::MAGNIFYING_GLASS)
            .show(ui, &mut self.filter);
        focus_once(&mut self.focused, &filter);
        self.agents(app, ui);
        self.others(app, ui);

        // With texts a team can begin before it has members.
        let is_empty = self.chosen.is_empty() && self.template.is_none();
        let none = is_empty.then_some("Choose at least one agent");
        let reason = name.as_ref().err().map(String::as_str).or(none);
        let blocked = app.model.blocked().or(reason);
        let count = text::plural(self.chosen.len() as u64, "agent", "agents");
        let label = match (&self.team, self.chosen.is_empty()) {
            (Some(_), true) => "Add".into(),
            (Some(_), false) => format!("Add {count}"),
            (None, true) => "Create team".into(),
            (None, false) => format!("Create with {count}"),
        };
        let mut next = Next::Stay;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let button = Button::new(&label)
                    .primary()
                    .tip("Ctrl+Enter")
                    .blocked(blocked);
                let clicked = ui.add(button).clicked();
                if ui.add(Button::new("Cancel")).clicked() {
                    next = Next::Close;
                }
                if (clicked || submit)
                    && blocked.is_none()
                    && let Ok(team) = &name
                {
                    self.submit(app, team.clone());
                    next = Next::Close;
                }
            });
        });
        next
    }

    fn submit(&mut self, app: &mut App, team: Label) {
        let agents = std::mem::take(&mut self.chosen);
        if let Some(template) = self.template.take() {
            let request = Request::Team(TeamAsk::FromTemplate {
                from: Sender::User,
                team: team.clone(),
                template,
            });
            // The agents follow once it is there.
            app.act(Manage::Begin { team, agents }.into(), request);
            return;
        }
        app.add_agents(&team, agents);
        if self.team.is_none() {
            app.open_team(team);
        }
    }

    /// The texts that a new team begins with, and whom it wants.
    fn start_from(&mut self, app: &App, ui: &mut Ui) {
        let all = app.loaded.templates();
        if all.is_empty() {
            return;
        }
        let place = all
            .iter()
            .position(|one| Some(&one.template.name) == self.template.as_ref());
        let chosen = place.map(|place| &all[place].template);
        let nothing = ("Nothing".into(), "You write what it is for later.".into());
        let options = all.iter().map(|one| {
            let about = text::clean(&one.template.about);
            (one.template.name.to_string(), about)
        });
        let options: Vec<_> = std::iter::once(nothing).chain(options).collect();
        let about = chosen.map_or_else(
            || "A template brings purpose, rules and roles".into(),
            |chosen| text::clean(&chosen.about),
        );
        let picked = setting(ui, "Start from", &about, |ui| {
            let select = Select {
                id: "template",
                name: "Start from",
                word: chosen.map_or("Nothing", |chosen| chosen.name.as_str()),
                width: SELECT,
                blocked: None,
            };
            select.show(ui, &options, Some(place.map_or(0, |place| place + 1)))
        });
        if let Some(chosen) = chosen.filter(|chosen| !chosen.roles.is_empty()) {
            let wanted = chosen.roles.iter().map(|place| {
                let (one, many) = match place.role {
                    TeamRole::Worker => ("worker", "workers"),
                    TeamRole::Reviewer => ("reviewer", "reviewers"),
                };
                text::plural(place.count.into(), one, many)
            });
            let wanted: Vec<_> = wanted.collect();
            let wanted = wanted.join(" and ");
            let words = format!("It wants {wanted}. You give the roles afterwards.");
            kit::note(ui, words);
        }
        if let Some(picked) = picked {
            let picked = picked.checked_sub(1).and_then(|place| all.get(place));
            self.template = picked.map(|one| one.template.name.clone());
        }
    }

    /// Asks for the name of a new team. Returns it, or what is wrong with it.
    fn name(&mut self, app: &App, ui: &mut Ui) -> Result<Label, String> {
        if let Some(team) = &self.team {
            return Ok(team.clone());
        }
        let field = Field::new("team name", "Team name, such as frontend").show(ui, &mut self.name);
        focus_once(&mut self.focused, &field);
        let typed = self.name.trim().trim_start_matches('@');
        if typed.is_empty() {
            return Err("Give the team a name".into());
        }
        let result = check_name(Named::Team, typed)
            .map_err(|error| error.hint())
            .and_then(|name| {
                let mut teams = app.model.status.iter().flat_map(|status| &status.teams);
                if teams.any(|team| team.name == name) {
                    return Err(format!("@{name} exists already. Add agents to it instead"));
                }
                Ok(name)
            });
        if let Err(reason) = &result {
            kit::text(ui, reason, theme::regular(theme::SMALL), Some(Tone::Warn));
        }
        result
    }

    /// What it means for other Humans, and why agents of theirs are missing.
    fn others(&self, app: &App, ui: &mut Ui) {
        let Some(status) = &app.model.status else {
            return;
        };
        if app.model.guest().is_some() {
            kit::note(
                ui,
                "The owner of this room decides about agents of others, and about teams that \
                 have some.",
            );
            return;
        }
        let owner = |address| people::other(app.model.agent(address)?.0);
        let chosen: BTreeSet<_> = self.chosen.iter().filter_map(owner).collect();
        for human in chosen {
            kit::note(
                ui,
                format!(
                    "{human} sees everything that is written to this team, and approves what \
                     reaches their agents."
                ),
            );
        }
        let theirs = |with: bool| {
            let machines = status.machines.iter();
            let machines = machines.filter(move |machine| machine.agents.is_empty() != with);
            machines.filter_map(people::other).collect::<BTreeSet<_>>()
        };
        let join = joining::command(&app.model);
        for human in theirs(false).difference(&theirs(true)) {
            kit::note(
                ui,
                format!(
                    "No agent of {human} is in this room yet. {human} types {join} in each \
                     Claude session that should take part."
                ),
            );
        }
    }

    fn agents(&mut self, app: &App, ui: &mut Ui) {
        let teams = app.model.status.iter().flat_map(|status| &status.teams);
        let members = teams
            .into_iter()
            .find(|team| Some(&team.name) == self.team.as_ref())
            .map_or(&[][..], |team| &team.members);
        let filter = self.filter.trim().to_lowercase();
        let is_guest = app.model.guest().is_some();
        let owner = |address: &Address| people::other(app.model.agent(address)?.0);
        let agents: Vec<_> = app
            .model
            .agents()
            .filter(|address| !members.contains(address))
            // Only the owner of a room adds agents of others to a team.
            .filter(|address| !(is_guest && owner(address).is_some()))
            .filter(|address| {
                address.to_string().contains(&filter)
                    || app.model.title(address).to_lowercase().contains(&filter)
            })
            .collect();
        if agents.is_empty() {
            kit::note(
                ui,
                match filter.is_empty() {
                    true => "Every agent is in this team already, or none has joined murmur yet.",
                    false => "No other agent has this name.",
                },
            );
            return;
        }
        ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for address in agents {
                let place = self.chosen.iter().position(|chosen| *chosen == address);
                let title = app.model.title(&address);
                let about = format!("{address}{}", people::of(owner(&address)));
                let name = format!("{title}, {about}");
                let line = Row {
                    id: Id::unique(("candidate", &address)),
                    height: theme::pressable(ui, 34.0),
                    selected: place.is_some(),
                    bleed: 0.0,
                    name: &name,
                };
                let response = row(ui, &line, |ui| {
                    let (glyph, tone) = match place {
                        Some(_) => (icons::CHECK_SQUARE, Tone::Accent),
                        None => (icons::SQUARE, Tone::Plain),
                    };
                    kit::icon(ui, glyph, theme::ICON_LIST, tone);
                    let named = app.model.named_fully(&address);
                    kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                    if let Some(of) = owner(&address) {
                        kit::faint(ui, format!("of {of}"));
                    }
                });
                if response.clicked() {
                    match place {
                        Some(place) => {
                            self.chosen.remove(place);
                        }
                        None => self.chosen.push(address),
                    }
                }
            }
        });
    }
}
