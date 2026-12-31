//! What the sheet for a new agent asks for: a start, or a wish to another Human.

use eframe::egui::Ui;
use murmur_core::NameProblem;
use murmur_proto::{MachineInfo, NewAgent as Wanted, Sender, StartAsk};

use super::{
    new_agent::{Does, Main, NewAgent},
    task_fields,
};
use crate::{
    app::App,
    icons,
    kit::{self, Checked, Refused},
    people,
    starting::Starting,
    text,
    theme::{self, Tone},
};

impl NewAgent {
    pub(super) fn start(&mut self, app: &mut App) {
        let Ok(name) = self.checked(app) else {
            return;
        };
        let model = self.model.trim();
        let agent = Wanted {
            folder: self.folder.clone(),
            create: self.create,
            name: Some(name),
            roles: self.roles.clone(),
            project: self.project.clone(),
            model: (!model.is_empty()).then(|| model.to_owned()),
            window: self.window,
            lead: false,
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
        if self.is_asked {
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
