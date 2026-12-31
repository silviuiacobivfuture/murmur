//! Asks for what an act on a task needs, or for a new task. What was typed stays
//! until it worked.

use eframe::egui::{Id, Key, Modifiers, ScrollArea, Ui};
use murmur_core::Address;
use murmur_proto::{
    Failure, MAX_TITLE, MIN_TITLE, PlaneId, Planned, ProjectInfo, Request, Sender, TaskAct,
    TaskAsk, TaskDraft, TaskInfo, Work, WorkRole,
};

use super::{
    Next, focus_once,
    task_fields::{long, pick},
    task_plan::{self, Plan, Writes},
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

/// What the Human can still want. All else is refused again, however sure they are.
const DOUBT: &str = "task.alike";

/// What the sheet is for.
#[derive(Clone)]
enum About {
    New,
    Act(Act, TaskInfo),
    Write(Writes, TaskInfo),
}

impl About {
    fn task(&self) -> Option<&TaskInfo> {
        match self {
            Self::New => None,
            Self::Act(_, task) | Self::Write(_, task) => Some(task),
        }
    }
}

pub struct TaskSheet {
    about: About,
    room: String,
    title: String,
    /// The words for an act, or why there should be a new task.
    words: String,
    done_when: String,
    not: String,
    who: Option<Address>,
    project: Option<PlaneId>,
    plan: Plan,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
}

impl TaskSheet {
    pub fn new_task(room: &str) -> Self {
        Self {
            about: About::New,
            room: room.to_owned(),
            title: String::new(),
            words: String::new(),
            done_when: String::new(),
            not: String::new(),
            who: None,
            project: None,
            plan: Plan::default(),
            failure: None,
            waiting: false,
            focused: false,
        }
    }

    pub fn about(act: Act, task: &TaskInfo, room: &str) -> Self {
        Self {
            about: About::Act(act, task.clone()),
            ..Self::new_task(room)
        }
    }

    /// A new one in the project with this ID.
    pub fn new_in(project: Option<PlaneId>, room: &str) -> Self {
        Self {
            project,
            ..Self::new_task(room)
        }
    }

    /// Its text, or its place among the others. `text` is what it says now.
    pub fn write(what: Writes, task: &TaskInfo, text: &str, room: &str) -> Self {
        let draft = task_plan::read_text(&task.title, text);
        Self {
            about: About::Write(what, task.clone()),
            title: draft.title,
            words: draft.why,
            done_when: draft.done_when,
            not: draft.not,
            plan: Plan::of(&task.place),
            ..Self::new_task(room)
        }
    }

    /// Whether this is what the sheet waits for.
    pub fn is_for(&self, key: Option<&str>) -> bool {
        let own = self.about.task().map(|task| task.key.as_str());
        self.waiting && own == key
    }

    pub fn refused(&mut self, failure: Failure) {
        (self.failure, self.waiting) = (Some(failure), false);
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let (title, word) = match &self.about {
            About::New if self.plan.is_goal => ("New task", "Create the goal"),
            About::New => ("New task", "Create the task"),
            About::Act(act, task) => (act.word_for(task), act.word_for(task)),
            About::Write(what, _) => (what.word(), "Save"),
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
                    About::Act(act, task) => self.act_fields(app, ui, act, &task),
                    About::Write(what, task) => self.write_fields(app, ui, what, &task),
                    About::New => self.new_fields(app, ui),
                }
                if let Some(failure) = &self.failure {
                    super::failure_lines(ui, failure);
                }
            });
        let lacks = self.lacks(app);
        let blocked = app.model.blocked().or(lacks.as_deref());
        let is_doubt = matches!(&self.failure, Some(one) if one.code == DOUBT);
        let is_danger = matches!(self.about, About::Act(Act::Cancel, _));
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
        if act == Act::Cancel && task.place.goal {
            kit::note(ui, "Its open tasks stop too. What is done stays done.");
        }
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

    /// Those of its project with the role that this needs. The lead reviews in all of
    /// them, and who worked on a task never does.
    fn agents(&mut self, app: &App, ui: &mut Ui, act: Act, task: &TaskInfo) {
        let role = match act {
            Act::Give => WorkRole::Worker,
            _ => WorkRole::Reviewer,
        };
        let all = app.model.settings().map_or(&[][..], |now| &now.agents);
        let is_review = role == WorkRole::Reviewer;
        let fits = |one: &&Work| {
            let has_role = one.roles.contains(&role);
            let is_its = has_role && one.project.as_ref() == Some(&task.project);
            let leads = is_review && app.model.is_lead(&one.agent);
            let did_it = is_review && task.worker.as_ref() == Some(&one.agent);
            (is_its || leads) && !did_it
        };
        let agents = all.iter().filter(fits).map(|one| one.agent.clone());
        let agents: Vec<_> = agents.collect();
        if agents.is_empty() {
            let words = format!(
                "No agent of {} is a {} yet. Open an agent and give it that role.",
                task.project,
                role.word()
            );
            kit::note(ui, words);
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
            .map(|(machine, agent)| look::agent_of(machine, agent).word);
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

    fn write_fields(&mut self, app: &App, ui: &mut Ui, what: Writes, task: &TaskInfo) {
        let title = text::one_line(&task.title, 100);
        kit::note(ui, format!("{} · {title}", task.key));
        match what {
            Writes::Text => {
                self.text_fields(ui);
                if task.place.careful.is_some() {
                    let words = "It is risky work, so you are asked again when the text changes.";
                    kit::note(ui, words);
                }
            }
            Writes::Place => self.plan.show(app, ui, &task.project, Some(&task.key)),
        }
    }

    fn text_fields(&mut self, ui: &mut Ui) {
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
        let help =
            "One line for each point, if there are several. The reviewer tries each of them.";
        long(ui, label, &mut self.done_when, Some(help), false);
        long(ui, "What is not part of it?", &mut self.not, None, true);
    }

    /// With only one there is nothing to choose.
    fn project_for<'a>(&self, app: &'a App) -> Option<&'a ProjectInfo> {
        match app.task_projects() {
            [one] => Some(one),
            all => all
                .iter()
                .find(|one| Some(&one.id) == self.project.as_ref()),
        }
    }

    fn new_fields(&mut self, app: &App, ui: &mut Ui) {
        self.text_fields(ui);
        let projects = app.task_projects();
        let names = projects
            .iter()
            .map(|one| (one.key.clone(), one.name.clone()));
        let now = projects
            .iter()
            .position(|one| Some(&one.id) == self.project.as_ref());
        if let Some(chosen) = pick(ui, "Project", &names.collect::<Vec<_>>(), now) {
            self.project = Some(projects[chosen].id.clone());
        }
        if let Some(key) = self.project_for(app).map(|one| one.key.clone()) {
            self.plan.show(app, ui, &key, None);
        }
        kit::note(
            ui,
            "Everybody in the project can read it in Plane. Leave out passwords and private \
             things.",
        );
    }

    /// What is missing before it can be sent.
    fn lacks(&self, app: &App) -> Option<String> {
        if self.waiting {
            return Some("It is on its way".into());
        }
        let is_empty = |text: &str| text.trim().is_empty();
        if let About::Write(Writes::Place, _) = &self.about {
            return None;
        }
        if let About::Act(act, _) = &self.about {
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
        let is_new = matches!(self.about, About::New);
        let is_open = is_new && self.project_for(app).is_none();
        is_open.then(|| "Choose a project first".into())
    }

    fn draft(&self) -> TaskDraft {
        let said = |text: &str| text.trim().to_owned();
        TaskDraft {
            title: said(&self.title),
            why: said(&self.words),
            done_when: said(&self.done_when),
            not: said(&self.not),
        }
    }

    fn send(&mut self, app: &mut App, sure: bool) {
        let from = Sender::User;
        let act = |act| {
            Some(TaskAsk::Act {
                from: Sender::User,
                act,
                sure,
            })
        };
        let draft = self.draft();
        let (key, said, ask) = match &self.about {
            About::Act(act, task) => {
                let ask = act.ask(&task.key, &self.words, self.who.as_ref(), sure);
                (Some(task.key.clone()), act.done(), ask)
            }
            About::Write(Writes::Text, task) => {
                let task = task.key.clone();
                let key = Some(task.clone());
                (key, "Changed", act(TaskAct::Edit { task, draft }))
            }
            About::Write(Writes::Place, task) => {
                let ask = TaskAsk::Plan {
                    from,
                    task: Planned::Known(task.key.clone()),
                    plan: self.plan.said(Some(&task.place)),
                    sure,
                };
                (Some(task.key.clone()), "Planned", Some(ask))
            }
            About::New => {
                let new = TaskAct::New {
                    team: None,
                    project: self.project_for(app).map(|one| one.id.clone()),
                    draft,
                    module: None,
                    later: false,
                };
                // Its place goes together with it, so that it happens as a whole.
                let ask = match self.plan.is_empty() {
                    true => act(new),
                    false => Some(TaskAsk::Plan {
                        from,
                        task: Planned::New(new),
                        plan: self.plan.said(None),
                        sure,
                    }),
                };
                let said = match self.plan.is_goal {
                    true => "Created the goal",
                    false => "Created the task",
                };
                (None, said, ask)
            }
        };
        let Some(ask) = ask else {
            return;
        };
        self.failure = None;
        self.waiting = app.act_in(&self.room, Action::Task { key, said }, Request::Task(ask));
    }
}
