//! Starts a new agent on any machine: where, in which folder and as what. What is not
//! allowed yet is said below the folder, and one press allows it and starts. A machine of
//! another Human gets a wish. What was typed stays until the agent is there.

use eframe::egui::{Key, Modifiers, ScrollArea, Ui};
use murmur_core::{Address, Label};
use murmur_proto::{
    Area, Failure, MachineInfo, ProjectRef, StartAsk, StartInfo, StartPlace, WorkRole,
};

use super::{
    Next, Overlay, focus_once,
    new_agent_allow::{Allow, is_closed, is_shown},
    new_agent_asks::{Does, Main, about, state},
    new_agent_folders::Folders,
    new_agent_goes::Begun,
    permit,
    pin::{PinPrompt, Then},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Select},
    people,
    starting::Starting,
    text::one_line,
    theme,
    views::fields::setting,
};

/// That the new one takes over as lead.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Leads {
    /// Who leaves the room as soon as the new one starts.
    pub removes: Option<Address>,
}

pub struct NewAgent {
    pub(crate) leads: Option<Leads>,
    pub(super) machine: Label,
    /// What there is on the machine, why that is not known, and what was asked for.
    pub(super) place: Option<StartPlace>,
    pub(super) failure: Option<Failure>,
    pub(super) waiting: Option<Starting>,
    pub(super) folder: Option<String>,
    pub(super) create: bool,
    pub(super) name: String,
    /// Somebody typed the name, so it stays.
    pub(super) is_named: bool,
    pub(super) roles: Vec<WorkRole>,
    pub(super) project: Option<ProjectRef>,
    pub(super) model: crate::views::tuning::Edit,
    pub(super) window: bool,
    /// Somebody chose it here. Otherwise it is the usual one of the machine.
    pub(super) chose_window: bool,
    pub(super) is_more: bool,
    /// The wish that this answers.
    pub(super) wish: Option<StartInfo>,
    pub(super) list: Option<Folders>,
    /// The yes that a start needs first.
    pub(super) allow: Allow,
    pub(super) begun: Option<Begun>,
    /// For a machine of another Human.
    pub(super) why: String,
    pub(super) asked: Option<String>,
    pub(super) focused: bool,
}

impl NewAgent {
    /// On this machine, or on one that is there.
    pub fn new(app: &App) -> Option<Self> {
        let all = &app.model.status.as_ref()?.machines;
        let own = || all.iter().filter(|machine| !machine.is_foreign);
        let first = own()
            .find(|machine| machine.is_this && machine.online)
            .or_else(|| own().find(|machine| machine.online))
            .or_else(|| own().next())
            .or_else(|| all.first())?;
        Some(Self::on(first.name.clone()))
    }

    pub fn on(machine: Label) -> Self {
        Self {
            leads: None,
            machine,
            place: None,
            failure: None,
            waiting: None,
            folder: None,
            create: false,
            name: String::new(),
            is_named: false,
            roles: Vec::new(),
            project: None,
            model: Default::default(),
            window: true,
            chose_window: false,
            is_more: false,
            wish: None,
            list: None,
            allow: Allow::default(),
            begun: None,
            why: String::new(),
            asked: None,
            focused: false,
        }
    }

    /// Says yes to a wish.
    pub fn answer(machine: Label, wish: StartInfo) -> Self {
        let name = wish.name.as_ref().map(ToString::to_string);
        Self {
            is_named: name.is_some(),
            name: name.unwrap_or_default(),
            wish: Some(wish),
            ..Self::on(machine)
        }
    }

    pub(super) fn found<'a>(&self, app: &'a App) -> Option<&'a MachineInfo> {
        let all = &app.model.status.as_ref()?.machines;
        all.iter().find(|machine| machine.name == self.machine)
    }

    pub(super) fn look(&mut self, app: &mut App) {
        self.failure = None;
        let machine = self.machine.clone();
        let starting = Starting::Look(machine.clone());
        self.send(app, starting, StartAsk::Look { machine });
    }

    /// Whether it went out. A refusal at once is shown by the window.
    pub(super) fn send(&mut self, app: &mut App, starting: Starting, ask: StartAsk) {
        self.failure = None;
        self.waiting = app.ask_start(starting.clone(), ask).then_some(starting);
    }

    fn choose_machine(&mut self, name: Label) {
        let wanted = std::mem::replace(self, Self::on(name));
        // What it is for and as what stays. The rest belongs to a machine.
        self.leads = wanted.leads;
        self.is_named = wanted.is_named;
        if wanted.is_named {
            self.name = wanted.name;
        }
        self.roles = wanted.roles;
        self.project = wanted.project;
        self.model = wanted.model;
        self.is_more = wanted.is_more;
        self.why = wanted.why;
        self.focused = true;
    }

    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        if self.begun.is_some() {
            return self.going(app, ui);
        }
        let Some(machine) = self.found(app).cloned() else {
            return Next::Close;
        };
        let may_look = !machine.is_foreign && machine.online && has_pin(app);
        if may_look
            && self.place.is_none()
            && self.waiting.is_none()
            && self.failure.is_none()
            && !app.model.is_locked()
        {
            self.look(app);
        }
        if self.list.is_some() {
            return self.folders(app, ui);
        }
        let title = match self.wish.as_ref().and_then(|info| info.wish.as_ref()) {
            Some(wish) => format!("An agent for {}", one_line(&wish.by, 60)),
            None if self.leads.is_some() => "New lead".into(),
            None => "New agent".into(),
        };
        if super::title(ui, &title) {
            return Next::Close;
        }
        let submit = ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::Enter));
        let mut below = theme::control(ui) + 24.0;
        if self.failure.is_some() {
            below += 110.0;
        }
        let area = ScrollArea::vertical()
            .id_salt("new agent")
            .max_height((ui.available_height() - below).max(80.0))
            .auto_shrink([false, true]);
        let main = area
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 16.0;
                self.machines(app, ui, &machine);
                self.parts(app, ui, &machine)
            })
            .inner;
        if let Some(failure) = &self.failure {
            super::failure_lines(ui, failure);
            let folder = self
                .folder
                .clone()
                .filter(|_| failure.code == "start.folder" && !self.create)
                .filter(|_| self.allow.folder.is_none());
            if let Some(folder) = folder
                && ui
                    .add(Button::new("Allow this folder").icon(icons::CHECK))
                    .clicked()
            {
                self.failure = None;
                self.allow = Allow::of(Some(folder));
            }
        }
        self.end(app, ui, main, submit)
    }

    fn end(&mut self, app: &mut App, ui: &mut Ui, main: Option<Main>, submit: bool) -> Next {
        let mut next = Next::Stay;
        let mut does = None;
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                if let Some(main) = &main {
                    let blocked = app.model.blocked().or(main.why_not.as_deref());
                    let button = Button::new(&main.word).primary().blocked(blocked);
                    let pressed = ui.add(button).clicked();
                    if pressed || (submit && blocked.is_none()) {
                        does = Some(main.does);
                    }
                }
                let word = if self.asked.is_some() {
                    "Close"
                } else {
                    "Cancel"
                };
                let cancel = ui.add(Button::new(word));
                focus_once(&mut self.focused, &cancel);
                if cancel.clicked() {
                    next = Next::Close;
                }
            });
        });
        match does {
            Some(Does::Look) => self.look(app),
            Some(Does::SetPin) => {
                let own = std::mem::replace(self, Self::on(self.machine.clone()));
                let then = Then::Open(Box::new(Overlay::NewAgent(Box::new(own))));
                app.overlay = Some(Overlay::Pin(PinPrompt::set_then(then)));
            }
            Some(Does::Start) => self.start(app),
            Some(Does::Open) => {
                // It looks again once that is closed.
                self.place = None;
                permit::open(app, &self.machine, Area::Starts);
            }
            Some(Does::Allow) => self.say_yes(app),
            Some(Does::Wish) => self.ask_owner(app),
            Some(Does::Other) => {
                if let Some(other) = self.other(app) {
                    self.choose_machine(other);
                }
            }
            None => {}
        }
        next
    }

    fn machines(&mut self, app: &App, ui: &mut Ui, machine: &MachineInfo) {
        let Some(status) = &app.model.status else {
            return;
        };
        let all = &status.machines;
        let options: Vec<_> = all
            .iter()
            .map(|one| (one.name.to_string(), about(one)))
            .collect();
        let now = all.iter().position(|one| one.name == machine.name);
        let is_answer = self.wish.is_some();
        let chosen = setting(ui, "Machine", &about(machine), |ui| {
            let word = machine.name.as_str();
            let select = Select {
                id: "start machine",
                name: &format!("Machine: {word}"),
                word,
                blocked: is_answer.then_some("They asked for this machine"),
            };
            select.show(ui, &options, now)
        });
        if let Some(chosen) = chosen {
            self.choose_machine(all[chosen].name.clone());
        }
    }

    /// What stands below the machine, and the main button for it.
    fn parts(&mut self, app: &mut App, ui: &mut Ui, machine: &MachineInfo) -> Option<Main> {
        if self.machine != machine.name {
            // Another one was chosen in this frame.
            return None;
        }
        if let Some(owner) = people::other(machine) {
            return self.wish_parts(app, ui, machine, owner);
        }
        let name = &machine.name;
        if !machine.online {
            let status = app.model.status.as_ref();
            let mut all = status.iter().flat_map(|status| &status.machines);
            let help = match all.any(|one| one.online && !one.is_foreign) {
                true => "Choose another machine, or turn it on. murmur then sees it by itself.",
                false => "Turn it on. murmur then sees it by itself.",
            };
            state(
                ui,
                icons::WIFI_SLASH,
                &format!("{name} cannot be reached"),
                help,
            );
            return Some(match self.other(app) {
                Some(other) => Main::new(format!("Use {other}"), Does::Other),
                None => Main::new("Look again", Does::Look),
            });
        }
        if !has_pin(app) {
            let help = "An agent has your rights on that computer. So each start needs the PIN \
                        of the room, and this room has none.";
            state(ui, icons::LOCK, "This needs a PIN", help);
            return Some(Main::new("Set a PIN", Does::SetPin));
        }
        if app.model.is_locked() {
            let what = format!(
                "murmur starts Claude in a folder on {name}. It joins this room as an agent."
            );
            kit::note(ui, what);
            kit::note(
                ui,
                "It has your rights on that computer, and uses your Claude account.",
            );
            return Some(Main::new("Unlock", Does::Look));
        }
        let Some(place) = &self.place else {
            if self.waiting.is_some() {
                let help = "This usually takes a moment.";
                state(ui, icons::HOURGLASS, &format!("Looking at {name}"), help);
                return None;
            }
            return Some(Main::new("Try again", Does::Look));
        };
        // Without a proof that counts there, it does not say which folders it has.
        if is_closed(place) && !is_shown(place) {
            let (title, help) = match place.is_paused {
                true => (
                    format!("{name} waits for your yes again"),
                    "You allowed it before, and the PIN changed since.",
                ),
                false => (
                    format!("{name} does not start agents yet"),
                    "One yes is enough. murmur shows first what it opens.",
                ),
            };
            state(ui, icons::HAND_PALM, &title, help);
            return Some(Main::new("Allow it", Does::Open));
        }
        if let Some(missing) = &place.missing {
            super::failure_lines(ui, missing);
            return Some(Main::new("Try again", Does::Look));
        }
        self.form(app, ui, machine);
        let is_busy = self.waiting.is_some();
        let wrong = self.checked(app).err().map(|error| error.to_string());
        // murmur gives a lead its name.
        let wrong = wrong.filter(|_| self.leads.is_none());
        let asks = self.needs_yes();
        let lacks = asks && self.allow.lacks_password();
        let wrong = wrong.or(lacks.then(|| "Type your murmur password".into()));
        let (word, does) = match asks {
            true => ("Allow and start", Does::Allow),
            false if self.leads.is_some() => ("Start the lead", Does::Start),
            false => ("Start agent", Does::Start),
        };
        Some(Main {
            why_not: is_busy.then(|| "It is starting".into()).or(wrong),
            ..Main::new(if is_busy { "Starting" } else { word }, does)
        })
    }
}

fn has_pin(app: &App) -> bool {
    app.model
        .status
        .as_ref()
        .is_some_and(|status| status.pin_set)
}
