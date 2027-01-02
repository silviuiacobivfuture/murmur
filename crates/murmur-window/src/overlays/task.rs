//! Asks for what an act on a task needs, or for a new task. What was typed stays
//! until it worked.

use eframe::egui::{Id, Key, Modifiers, ScrollArea, Ui};
use murmur_core::Address;
use murmur_proto::{
    Failure, MAX_TITLE, MIN_TITLE, PlaneId, Planned, ProjectInfo, Request, Sender, TaskAct,
    TaskAsk, TaskDraft, TaskInfo, TaskState, Work, WorkRole,
};

mod send;
mod who;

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
    /// Who does a new one.
    next: who::Who,
    project: Option<PlaneId>,
    plan: Plan,
    failure: Option<Failure>,
    waiting: bool,
    focused: bool,
    /// Nobody here can do it, so it goes on with the agents of the room.
    to_agents: bool,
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
            next: who::Who::default(),
            project: None,
            plan: Plan::default(),
            failure: None,
            waiting: false,
            focused: false,
            to_agents: false,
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
        if self.to_agents {
            app.open_section(ui.ctx(), "agents");
            return Next::Close;
        }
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
        let title = text::plain_line(&task.title, 100);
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
        if act == Act::ToReview {
            let help = "Such as: I paid an order with a test card.";
            long(
                ui,
                "How was that checked?",
                &mut self.done_when,
                Some(help),
                false,
            );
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
            self.to_agents = ui
                .add(Button::new("Show the agents").icon(icons::ROBOT))
                .clicked();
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
        let title = text::plain_line(&task.title, 100);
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
            self.who_fields(app, ui, &key);
            self.plan.show(app, ui, &key, None);
        }
        kit::note(
            ui,
            "Everybody in the project can read it in Plane. Leave out passwords and private \
             things.",
        );
    }
}
