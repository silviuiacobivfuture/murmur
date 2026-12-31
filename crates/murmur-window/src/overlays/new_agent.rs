//! Starts a new agent on any machine: where, in which folder and as what. A machine
//! that does not allow it yet offers the yes right here, and one of another Human a
//! wish. What was typed stays until the agent is there, also after a refusal.

use eframe::egui::{Key, Modifiers, ScrollArea, Ui};
use murmur_core::{Label, NameCheck, NameError, Named, slug};
use murmur_proto::{
    Failure, MachineInfo, ProjectRef, StartAsk, StartInfo, StartPlace, StartReply, WorkRole,
};

use super::{
    Next, Overlay, focus_once,
    new_agent_allow::Allow,
    new_agent_asks::{base_name, state},
    new_agent_folders::Folders,
    new_agent_goes::Begun,
    pin::{PinPrompt, Then},
};
use crate::{
    app::App,
    control, icons,
    kit::{self, Button, Select},
    people,
    starting::Starting,
    text::one_line,
    theme,
    views::fields::setting,
};

pub struct NewAgent {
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
    pub(super) model: String,
    pub(super) window: bool,
    pub(super) is_more: bool,
    /// The wish that this answers.
    pub(super) wish: Option<StartInfo>,
    pub(super) list: Option<Folders>,
    pub(super) allow: Option<Allow>,
    pub(super) begun: Option<Begun>,
    /// For a machine of another Human.
    pub(super) why: String,
    pub(super) is_asked: bool,
    pub(super) focused: bool,
}

/// The button that goes on, and why it cannot now.
pub(super) struct Main {
    pub word: String,
    pub why_not: Option<String>,
    pub does: Does,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Does {
    Look,
    SetPin,
    Start,
    Allow,
    Wish,
}

impl Main {
    pub fn new(word: impl Into<String>, does: Does) -> Self {
        Self {
            word: word.into(),
            why_not: None,
            does,
        }
    }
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
            model: String::new(),
            window: true,
            is_more: false,
            wish: None,
            list: None,
            allow: None,
            begun: None,
            why: String::new(),
            is_asked: false,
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

    pub fn waits_for(&self, starting: &Starting) -> bool {
        self.waiting.as_ref() == Some(starting)
    }

    pub fn asks_secret(&self) -> bool {
        self.allow.is_some()
    }

    pub fn refused(&mut self, failure: Failure) {
        let waited = self.waiting.take();
        self.stop_reading();
        // The PIN was not given, and the sheet asks for it again.
        if failure.code == control::LOCKED && matches!(waited, Some(Starting::Look(_))) {
            return;
        }
        if let Some(allow) = &mut self.allow {
            allow.refused(&failure.code);
        }
        self.failure = Some(failure);
    }

    /// Takes what this waited for, and asks for what comes next.
    pub fn answered(&mut self, app: &mut App, reply: Option<StartReply>) {
        let waited = self.waiting.take();
        self.failure = None;
        match (waited, reply) {
            (Some(Starting::Look(_)), Some(StartReply::Place(place))) => self.placed(*place),
            (Some(Starting::Browse(folder, _)), Some(StartReply::Folders(list))) => {
                debug_assert_eq!(folder, self.machine);
                self.listed(list);
            }
            (Some(Starting::Allow(_)), _) => {
                // The folder that it was for is chosen once the machine said it.
                if let Some(folder) = self.allow.take().and_then(|allow| allow.folder) {
                    self.choose(app, Some(folder), false);
                }
                self.place = None;
            }
            (Some(Starting::New(machine)), Some(StartReply::Begun { id })) => {
                self.begun = Some(Begun::new(machine, id, None));
                self.wish = None;
            }
            (Some(Starting::Wish(_)), _) => self.is_asked = true,
            _ => {}
        }
    }

    fn placed(&mut self, place: StartPlace) {
        self.window = self.window && place.no_window.is_none();
        if !place.allowed || place.is_paused {
            self.allow = Some(Allow::default());
        } else if self.folder.is_none() {
            let first = place.recent.iter().find(|folder| folder.allowed);
            if let Some(first) = first {
                self.folder = Some(first.path.clone());
            }
        }
        self.place = Some(place);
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

    pub(super) fn taken(&self, app: &App) -> Vec<Label> {
        let found = self.found(app);
        found.map_or_else(Vec::new, |machine| {
            machine.agents.iter().map(|one| one.name.clone()).collect()
        })
    }

    pub(super) fn choose(&mut self, app: &App, folder: Option<String>, create: bool) {
        self.folder = folder;
        self.create = create;
        self.list = None;
        self.propose_name(app);
    }

    /// The name of the folder, unless somebody typed one.
    pub(super) fn propose_name(&mut self, app: &App) {
        if self.is_named {
            return;
        }
        let folder = self.folder.as_deref().unwrap_or("agent");
        let base = slug(base_name(folder));
        let taken = self.taken(app);
        let check = NameCheck::new(Named::Agent).taken(&taken);
        self.name = match check.check(&base) {
            Ok(name) => name.to_string(),
            Err(error) => error.free.map_or(base, |free| free.to_string()),
        };
    }

    pub(super) fn checked(&self, app: &App) -> Result<Label, NameError> {
        let taken = self.taken(app);
        let check = NameCheck::new(Named::Agent).taken(&taken);
        check.check(&self.name)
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
                .filter(|_| failure.code == "start.folder");
            if let Some(folder) = folder
                && ui
                    .add(Button::new("Allow this folder").icon(icons::CHECK))
                    .clicked()
            {
                self.allow_folder(Some(folder));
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
                let word = if self.is_asked { "Close" } else { "Cancel" };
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
            Some(Does::Allow) => self.say_yes(app),
            Some(Does::Wish) => self.ask_owner(app),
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
            return None;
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
        if self.allow.is_some() {
            return self.allow_parts(ui, machine);
        }
        if let Some(missing) = &place.missing {
            super::failure_lines(ui, missing);
            return Some(Main::new("Try again", Does::Look));
        }
        self.form(app, ui, machine);
        let is_busy = self.waiting.is_some();
        let wrong = self.checked(app).err().map(|error| error.to_string());
        Some(Main {
            why_not: is_busy.then(|| "It is starting".into()).or(wrong),
            ..Main::new(
                if is_busy { "Starting" } else { "Start agent" },
                Does::Start,
            )
        })
    }
}

fn has_pin(app: &App) -> bool {
    app.model
        .status
        .as_ref()
        .is_some_and(|status| status.pin_set)
}

fn about(machine: &MachineInfo) -> String {
    if let Some(owner) = people::other(machine) {
        return format!("It belongs to {owner}. You can ask for an agent.");
    }
    match (machine.online, machine.is_this) {
        (false, _) => "It is off or cannot be reached.".into(),
        (_, true) => "This machine.".into(),
        _ => "Yours.".into(),
    }
}
