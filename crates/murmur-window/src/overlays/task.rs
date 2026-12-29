//! Asks for what an act on a task needs, or for a new task. What was typed stays
//! until it worked.

use eframe::egui::{Id, Key, Modifiers, ScrollArea, Ui};
use murmur_core::{Address, Label as Name};
use murmur_proto::{
    Failure, MAX_TITLE, MIN_TITLE, PlaneId, Request, Sender, TaskAct, TaskAsk, TaskDraft, TaskInfo,
    TeamInfo, TeamRole,
};

use super::{
    Next, focus_once,
    task_fields::{long, pick},
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button, Checked, Row},
    look, text,
    theme::{self, Tone},
    views::task_acts::Act,
};

/// The codes of what the Human can still want.
const DOUBTS: [&str; 2] = ["task.form", "task.alike"];

pub struct TaskSheet {
    /// `None` for a new task.
    about: Option<(Act, TaskInfo)>,
    room: String,
    title: String,
    /// The words for an act, or why there should be a new task.
    words: String,
    done_when: String,
    not: String,
    who: Option<Address>,
    team: Option<Name>,
    project: Option<PlaneId>,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

impl TaskSheet {
    pub fn new_task(room: &str) -> Self {
        Self {
            about: None,
            room: room.to_owned(),
            title: String::new(),
            words: String::new(),
            done_when: String::new(),
            not: String::new(),
            who: None,
            team: None,
            project: None,
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn about(act: Act, task: &TaskInfo, room: &str) -> Self {
        Self {
            about: Some((act, task.clone())),
            ..Self::new_task(room)
        }
    }

    /// Whether this is what the sheet waits for.
    pub fn is_for(&self, key: Option<&str>) -> bool {
        let own = self.about.as_ref().map(|(_, task)| task.key.as_str());
        self.waiting && own == key
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.failure, self.waiting) = (Some(failure), false);
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let word = match &self.about {
            Some((act, task)) => act.word(task.state),
            None => "Create the task",
        };
        let title = if self.about.is_some() {
            word
        } else {
            "New task"
        };
        if super::title(ui, title) {
            return Next::Close;
        }
        let submit = ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        let below = theme::control(ui) + 24.0;
        ScrollArea::vertical()
            .id_salt("task sheet")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, !theme::is_small(ui)])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                match self.about.clone() {
                    Some((act, task)) => self.act_fields(app, ui, act, &task),
                    None => self.new_fields(app, ui),
                }
                if let Some(failure) = &self.failure {
                    super::failure_lines(ui, failure);
                }
            });
        let lacks = self.lacks(app);
        let blocked = app.model.blocked().or(lacks.as_deref());
        let is_doubt = matches!(&self.failure, Some(one) if DOUBTS.contains(&one.code.as_str()));
        let is_danger = matches!(self.about, Some((Act::Cancel, _)));
        let mut next = Next::Stay;
        let mut send = submit && blocked.is_none();
        let mut sure = false;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let yes = Button::new(word).tip("Ctrl+Enter").blocked(blocked);
                let yes = if is_danger {
                    yes.danger()
                } else {
                    yes.primary()
                };
                send |= ui.add(yes).clicked();
                if is_doubt {
                    sure = ui
                        .add(Button::new("Do it anyway").blocked(blocked))
                        .clicked();
                }
                let later = ui.add(Button::new("Not now"));
                focus_once(&mut self.focused, &later);
                if later.clicked() {
                    next = Next::Close;
                }
            });
        });
        if send || sure {
            self.send(app, sure);
        }
        next
    }

    fn act_fields(&mut self, app: &App, ui: &mut Ui, act: Act, task: &TaskInfo) {
        let title = text::one_line(&task.title, 100);
        kit::note(ui, format!("{} · {title}", task.key));
        if act.needs_agent() {
            self.agents(app, ui, act, task);
        }
        if let Some(words) = act.words() {
            let field = long(
                ui,
                words.label,
                &mut self.words,
                Some(words.help),
                words.is_optional,
            );
            if !act.needs_agent() {
                focus_once(&mut self.focused, &field);
            }
        }
    }

    /// Members with the role that this needs. Who worked on a task never reviews
    /// it.
    fn agents(&mut self, app: &App, ui: &mut Ui, act: Act, task: &TaskInfo) {
        let role = match act {
            Act::Give => TeamRole::Worker,
            _ => TeamRole::Reviewer,
        };
        let teams = app.task_teams();
        let team = teams.iter().find(|team| team.name == task.team);
        let members = team
            .and_then(|team| team.settings.as_ref())
            .map_or(&[][..], |settings| &settings.members);
        let fits = |agent: &Address| act == Act::Give || task.worker.as_ref() != Some(agent);
        let agents: Vec<_> = members
            .iter()
            .filter(|member| member.roles.contains(&role) && fits(&member.agent))
            .map(|member| member.agent.clone())
            .collect();
        if agents.is_empty() {
            let words = "has the role for this. Give one the role in the team first.";
            kit::note(ui, format!("No agent of @{} {words}", task.team));
            return;
        }
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for who in agents {
                self.agent(app, ui, who);
            }
        });
    }

    fn agent(&mut self, app: &App, ui: &mut Ui, who: Address) {
        let state = app
            .model
            .agent(&who)
            .map(|(machine, agent)| look::agent(agent.status, machine.online).word);
        let selected = self.who.as_ref() == Some(&who);
        let title = app.model.title(&who);
        let named = app.model.named_fully(&who);
        let row = Row {
            id: Id::unique(("task agent", &who)),
            height: match kit::is_tight(ui) {
                true => 48.0,
                false => 38.0,
            },
            selected,
            bleed: 0.0,
            name: &format!("{title}, {who}, {}", state.as_deref().unwrap_or_default()),
        };
        let response = kit::row(ui, &row, |ui| {
            let (glyph, tone) = match selected {
                true => (icons::CHECK, Tone::Accent),
                false => (icons::ROBOT, Tone::Plain),
            };
            kit::icon(ui, glyph, theme::ICON_LIST, tone);
            kit::right(ui, |ui| {
                kit::faint(ui, state.unwrap_or_default());
                let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
                ui.with_layout(across, |ui| {
                    kit::agent_name(ui, &named, theme::medium(theme::BODY), "");
                });
            });
        });
        if response.clicked() {
            self.who = Some(who);
        }
    }

    fn new_fields(&mut self, app: &App, ui: &mut Ui) {
        let help = format!(
            "Everyday words, {MIN_TITLE} to {MAX_TITLE} characters. Such as: Customers can pay \
             by card."
        );
        let field = Checked::new("task title", "What should somebody be able to do then?")
            .help(Some(&help))
            .show(ui, &mut self.title);
        focus_once(&mut self.focused, &field);
        long(ui, "Why?", &mut self.words, None, false);
        let label = "How can anybody tell that it is done?";
        long(ui, label, &mut self.done_when, None, false);
        long(ui, "What is not part of it?", &mut self.not, None, true);
        let teams = app.task_teams();
        let Some(team) = self.team_of(&teams) else {
            return;
        };
        let names = teams
            .iter()
            .map(|team| (format!("@{}", team.name), String::new()));
        let now = teams.iter().position(|one| one.name == team.name);
        if let Some(chosen) = pick(ui, "Team", &names.collect::<Vec<_>>(), now) {
            (self.team, self.project) = (Some(teams[chosen].name.clone()), None);
        }
        let projects = team
            .settings
            .map_or(Vec::new(), |settings| settings.projects);
        let names = projects
            .iter()
            .map(|one| (one.name.clone(), one.key.clone()));
        let now = projects
            .iter()
            .position(|one| Some(&one.id) == self.project.as_ref());
        if let Some(chosen) = pick(ui, "Project", &names.collect::<Vec<_>>(), now) {
            self.project = Some(projects[chosen].id.clone());
        }
        kit::note(
            ui,
            "Everybody in the project can read it in Plane. Leave out passwords and private \
             things.",
        );
    }

    fn team_of(&self, teams: &[TeamInfo]) -> Option<TeamInfo> {
        let chosen = teams
            .iter()
            .find(|team| Some(&team.name) == self.team.as_ref());
        chosen.or(teams.first()).cloned()
    }

    /// What is missing before it can be sent.
    fn lacks(&self, app: &App) -> Option<String> {
        if self.waiting {
            return Some("It is on its way".into());
        }
        let is_empty = |text: &str| text.trim().is_empty();
        if let Some((act, _)) = &self.about {
            if act.needs_agent() && self.who.is_none() {
                return Some("Choose an agent first".into());
            }
            let words = act.words().filter(|words| !words.is_optional);
            return words
                .filter(|_| is_empty(&self.words))
                .map(|_| "Write it first".into());
        }
        let length = self.title.trim().chars().count();
        if !(MIN_TITLE..=MAX_TITLE).contains(&length) {
            return Some(format!(
                "The title needs {MIN_TITLE} to {MAX_TITLE} characters"
            ));
        }
        if is_empty(&self.words) || is_empty(&self.done_when) {
            return Some("Say why, and when it is done".into());
        }
        let team = self.team_of(&app.task_teams())?;
        let projects = team.settings.map_or(0, |settings| settings.projects.len());
        (projects > 1 && self.project.is_none()).then(|| "Choose a project first".into())
    }

    fn send(&mut self, app: &mut App, sure: bool) {
        let (key, said, ask) = match &self.about {
            Some((act, task)) => {
                let ask = act.ask(&task.key, &self.words, self.who.as_ref(), sure);
                (Some(task.key.clone()), act.done(), ask)
            }
            None => {
                let said = |text: &str| text.trim().to_owned();
                let ask = self.team_of(&app.task_teams()).map(|team| TaskAsk::Act {
                    from: Sender::User,
                    act: TaskAct::New {
                        team: team.name,
                        project: self.project.clone(),
                        draft: TaskDraft {
                            title: said(&self.title),
                            why: said(&self.words),
                            done_when: said(&self.done_when),
                            not: said(&self.not),
                        },
                        module: None,
                        later: false,
                    },
                    sure,
                });
                (None, "Created the task", ask)
            }
        };
        let Some(ask) = ask else {
            return;
        };
        self.failure = None;
        self.waiting = app.act_in(&self.room, Action::Task { key, said }, Request::Task(ask));
    }
}
