//! What the sheet for a new agent asks for: a start, or a wish to another Human.

use eframe::egui::Ui;
use murmur_core::{Label, NameCheck, NameError, NameProblem, Named, slug};
use murmur_proto::{
    Failure, MachineInfo, NewAgent as Wanted, Sender, StartAsk, StartLack, StartPlace, StartReply,
};

use super::{
    dismiss, new_agent::NewAgent, new_agent_allow::Allow, new_agent_goes::Begun, task_fields,
};
use crate::{
    app::App,
    control, icons,
    kit::{self, Checked, Refused},
    people,
    starting::Starting,
    text,
    theme::{self, Tone},
    views::starts,
};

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
    /// The yes for the machine.
    Open,
    /// The one for a folder or the machine, and then the start.
    Allow,
    Wish,
    /// Goes on with a machine that is there.
    Other,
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
    /// Another machine of the Human on which one can start now.
    pub(super) fn other(&self, app: &App) -> Option<Label> {
        let all = &app.model.status.as_ref()?.machines;
        let mut own = all.iter().filter(|one| !one.is_foreign);
        let fit = own.find(|one| one.name != self.machine && StartLack::of(one).is_none());
        fit.map(|one| one.name.clone())
    }

    pub(super) fn taken(&self, app: &App) -> Vec<Label> {
        let found = self.found(app);
        found.map_or_else(Vec::new, |machine| {
            machine.agents.iter().map(|one| one.name.clone()).collect()
        })
    }

    pub(super) fn choose(&mut self, app: &App, folder: Option<String>, create: bool) {
        self.folder = folder;
        self.allow = Allow::default();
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

    pub fn waits_for(&self, starting: &Starting) -> bool {
        self.waiting.as_ref() == Some(starting)
    }

    pub fn asks_secret(&self) -> bool {
        self.allow.asks_secret()
    }

    pub fn refused(&mut self, failure: Failure) {
        let waited = self.waiting.take();
        self.stop_reading();
        // The PIN was not given, and the sheet asks for it again.
        if failure.code == control::LOCKED && matches!(waited, Some(Starting::Look(_))) {
            return;
        }
        if matches!(waited, Some(Starting::Allow(_))) {
            self.allow.refused(&failure.code);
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
            (Some(Starting::Allow(_)), _) => self.allowed(app),
            (Some(Starting::New(machine)), Some(StartReply::Begun { id })) => {
                self.begun = Some(Begun::new(machine, id, None));
                self.wish = None;
                // Only now there is a new one, so the old one may go.
                let old = self.leads.as_mut().and_then(|leads| leads.removes.take());
                if let Some(old) = old {
                    dismiss::remove(app, old, None);
                }
            }
            (Some(Starting::Wish(_)), reply) => {
                self.asked = Some(match reply {
                    Some(StartReply::Begun { id }) => id,
                    _ => String::new(),
                });
            }
            _ => {}
        }
    }

    fn placed(&mut self, place: StartPlace) {
        if !self.chose_window {
            self.window = place.usual_window.unwrap_or(true);
        }
        self.window = self.window && place.no_window.is_none();
        // For a lead, murmur's own folder is enough.
        if self.folder.is_none() && self.leads.is_none() {
            let first = place.recent.iter().find(|folder| folder.allowed);
            if let Some(first) = first {
                self.folder = Some(first.path.clone());
            }
        }
        self.place = Some(place);
    }

    pub(super) fn start(&mut self, app: &mut App) {
        let name = match &self.leads {
            Some(_) => None,
            None => match self.checked(app) {
                Ok(name) => Some(name),
                Err(_) => return,
            },
        };
        let tune = self.model.tune.clone();
        let agent = Wanted {
            folder: self.folder.clone(),
            create: self.create,
            name,
            roles: self.roles.clone(),
            project: self.project.clone(),
            model: tune.model,
            effort: tune.effort,
            window: Some(self.window),
            lead: self.leads.is_some(),
        };
        let machine = self.machine.clone();
        let ask = match &self.wish {
            Some(wish) => StartAsk::Answer {
                machine,
                id: wish.id.clone(),
                agent: Some(agent),
            },
            None => StartAsk::New { machine, agent },
        };
        self.send(app, Starting::New(self.machine.clone()), ask);
    }

    pub(super) fn wish_parts(
        &mut self,
        app: &App,
        ui: &mut Ui,
        machine: &MachineInfo,
        owner: &str,
    ) -> Option<Main> {
        let name = &machine.name;
        if let Some(id) = &self.asked {
            let mut all = starts::asked_for(machine).into_iter();
            let said = all.find(|one| one.id == *id).and_then(|one| one.answer);
            if said.is_some() {
                let (glyph, _, title, help) = starts::answer(said, owner);
                state(ui, glyph, &title, &help);
                return None;
            }
            let help = format!(
                "The agent starts only if they say yes, and then appears on {name}. The \
                 question stays there for 24 hours."
            );
            state(ui, icons::CHECK_CIRCLE, &format!("Asked {owner}"), &help);
            return None;
        }
        let what =
            format!("Only {owner} can start an agent on {name}. murmur shows them your question.");
        kit::note(ui, what);
        task_fields::long(ui, "What is it for?", &mut self.why, None, false);
        let checked = self.checked(app);
        let refused = checked.as_ref().err();
        let refused = refused.filter(|error| error.problem != NameProblem::Empty);
        let refused = refused.map(Refused::from);
        let field = Checked::new("start name", "Name")
            .help(Some("You can leave it empty."))
            .refused(refused.as_ref())
            .show(ui, &mut self.name);
        self.is_named |= field.changed();
        let why_not = if self.waiting.is_some() {
            Some("It is being sent".into())
        } else if self.why.trim().is_empty() {
            Some("Say first what it is for".into())
        } else {
            refused.map(|refused| refused.what)
        };
        Some(Main {
            why_not,
            ..Main::new(format!("Ask {owner}"), Does::Wish)
        })
    }

    pub(super) fn ask_owner(&mut self, app: &mut App) {
        let owner = self.found(app).and_then(people::other).map(str::to_owned);
        let ask = StartAsk::Wish {
            machine: self.machine.clone(),
            from: Sender::User,
            name: self.checked(app).ok(),
            why: self.why.trim().to_owned(),
        };
        self.send(app, Starting::Wish(owner.unwrap_or_default()), ask);
    }
}

/// What a machine is, for the choice of one.
pub(super) fn about(machine: &MachineInfo) -> String {
    if let Some(owner) = people::other(machine) {
        return format!("It belongs to {owner}. You can ask for an agent.");
    }
    match (machine.online, machine.is_this) {
        (false, _) => "It is off or cannot be reached.".into(),
        (_, true) => "This machine.".into(),
        _ => "Yours.".into(),
    }
}

/// The last part of a path of any system.
pub(super) fn base_name(path: &str) -> &str {
    let path = path.trim_end_matches(['/', '\\']);
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// One thing that is so now, with what helps.
pub(super) fn state(ui: &mut Ui, glyph: &str, title: &str, help: &str) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        kit::icon(ui, glyph, theme::ICON_LIST, Tone::Plain);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::text(ui, title, theme::medium(theme::BODY), None);
            kit::note(ui, help);
        });
    });
}

/// A failure of a machine as a sentence. It begins small, for an error line.
pub(super) fn sentence(words: &str) -> String {
    let words = text::one_line(words, 300);
    let mut letters = words.chars();
    let first = letters.next().map(|one| one.to_uppercase().to_string());
    let end = if words.ends_with(['.', '!', '?']) {
        ""
    } else {
        "."
    };
    format!("{}{}{end}", first.unwrap_or_default(), letters.as_str())
}
