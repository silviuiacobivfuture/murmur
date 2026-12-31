//! The controls that several screens share, each with made-up contents, for
//! tests and pictures. The page has the same in `tests/gallery.js`.

mod samples;

use eframe::egui::{Align, Context, Layout, Ui};
use murmur_proto::Failure;

use crate::{
    icons,
    kit::{
        self, Answer, Asking, Button, Checked, Chosen, Edited, Entry, Part, Step, Undo, Undone,
        Updating, ValueRow, Versioned, Went,
    },
    overlays,
    theme::{self, Tone},
};

use samples::{change, leaving, machine, wrong_name};

const ROLES: [&str; 3] = ["worker", "reviewer", "tester"];
const PARTS: [Part<'_>; 5] = [
    part("about", icons::CHAT_TEXT, "About"),
    part("in-project", icons::USERS_THREE, "Agents of a project"),
    part("name", icons::PENCIL_SIMPLE, "Name"),
    part("plane", icons::CHECK_SQUARE, "Tasks"),
    part("versions", icons::ARROWS_CLOCKWISE, "Versions"),
];

const fn part(id: &'static str, glyph: &'static str, title: &'static str) -> Part<'static> {
    Part {
        id,
        glyph,
        title,
        folded: None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sheet {
    Change,
    Leave,
}

pub struct Gallery {
    /// What was asked for, as the engine would get it.
    pub said: Vec<String>,
    pub purpose: String,
    pub done: String,
    pub rules: String,
    pub name: String,
    pub roles: Vec<&'static str>,
    key: String,
    sheet: Option<(Sheet, Asking)>,
    undo: Option<Undo>,
}

impl Gallery {
    pub fn new(ctx: &Context) -> Self {
        theme::install(ctx);
        Self {
            said: Vec::new(),
            purpose: "Sell our coffee online, in three countries.".into(),
            done: String::new(),
            rules: "- No price changes without me.\n- Tests run before every release.".into(),
            name: "lead".into(),
            roles: vec!["worker"],
            key: String::new(),
            sheet: None,
            undo: None,
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = 12.0;
        self.head(ui);
        kit::sections(ui, "room", &PARTS, |ui, part| match part {
            "about" => self.about(ui),
            "in-project" => self.in_project(ui),
            "name" => self.names(ui),
            "plane" => self.plane(ui),
            _ => self.versions(ui),
        });
        self.above(ui.ctx());
    }

    fn head(&mut self, ui: &mut Ui) {
        kit::controls(ui, |ui| {
            kit::right(ui, |ui| {
                let entries = [
                    Entry {
                        glyph: icons::PENCIL_SIMPLE,
                        name: "Rename",
                        about: "Messages and tasks stay with it",
                        blocked: None,
                    },
                    Entry {
                        glyph: icons::TRASH,
                        name: "Remove conversation",
                        about: "Messages stay until their time to be kept is over",
                        blocked: None,
                    },
                    Entry {
                        glyph: icons::SIGN_IN,
                        name: "Leave the room",
                        about: "",
                        blocked: Some("Only possible at desk"),
                    },
                ];
                match kit::action_menu(ui, "shop menu", "More for @shop", &entries) {
                    Some(0) => self.say("rename"),
                    Some(1) => {
                        self.say("removed");
                        self.undo = Some(Undo::new("Conversation with @shop removed"));
                    }
                    Some(_) => self.say("never"),
                    None => {}
                }
                if ui.add(Button::new("Leave").danger()).clicked() {
                    self.sheet = Some((Sheet::Leave, Asking::default()));
                }
                if ui.add(Button::new("Change")).clicked() {
                    self.sheet = Some((Sheet::Change, Asking::default()));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, "@shop", theme::bold(theme::TITLE), None);
                });
            });
        });
    }

    fn say(&mut self, what: impl Into<String>) {
        self.said.push(what.into());
    }

    fn about(&mut self, ui: &mut Ui) {
        let row = ValueRow {
            about: Some("Written by you"),
            ..ValueRow::new("purpose", "Purpose", &self.purpose)
        };
        if let Some(Edited::Saved(text)) = row.show(ui, |_| None) {
            self.purpose = text;
        }
        let row = ValueRow {
            none: Some("Not written yet"),
            ..ValueRow::new("done", "Done means", &self.done)
        };
        if let Some(Edited::Saved(text)) = row.show(ui, |_| None) {
            self.done = text;
        }
        let row = ValueRow {
            about: Some("Written by api@desk, 10 min ago"),
            back: Some("Put back"),
            help: Some("Every agent reads them."),
            is_long: true,
            ..ValueRow::new("rules", "Rules", &self.rules)
        };
        match row.show(ui, |_| None) {
            Some(Edited::Saved(text)) => self.rules = text,
            Some(Edited::Back) => self.say("back"),
            None => {}
        }
    }

    fn in_project(&mut self, ui: &mut Ui) {
        one_agent(
            ui,
            (icons::LIGHTNING, Tone::Accent),
            ["Website", "web@laptop"],
            |ui| {
                kit::role_chips(ui, &["worker", "reviewer"]);
            },
        );
        let chosen = self.roles.clone();
        let mut pressed = None;
        one_agent(
            ui,
            (icons::CHECK_CIRCLE, Tone::Good),
            ["API", "api@desk"],
            |ui| {
                pressed = kit::role_choice(ui, "api@desk", &ROLES, &chosen, None);
            },
        );
        match pressed {
            Some((name, true)) => self.roles.push(name),
            Some((name, false)) => self.roles.retain(|role| *role != name),
            None => {}
        }
    }

    fn names(&mut self, ui: &mut Ui) {
        let refused = wrong_name(self.name.trim());
        Checked::new("agent name", "Name of the agent")
            .hint("api")
            .help(Some("It becomes its address, such as api@desk."))
            .refused(refused.as_ref())
            .show(ui, &mut self.name);
    }

    fn plane(&mut self, ui: &mut Ui) {
        let step = |title, went, said| Step { title, went, said };
        let list = [
            step(
                "Address",
                Went::Done,
                Some("plane.example.com works, 1.4.1"),
            ),
            step("Key", Went::Failed, Some("Plane does not know this key")),
            step("Accounts", Went::Later, None),
            step("Projects", Went::Later, None),
        ];
        kit::steps(ui, &list, |ui, index| {
            if index == 1 {
                Checked::new("plane key", "Key from Plane")
                    .secret()
                    .help(Some(
                        "Made in Plane under Profile, API tokens. It stays on desk.",
                    ))
                    .show(ui, &mut self.key);
            }
        });
    }

    fn versions(&mut self, ui: &mut Ui) {
        let failure = Failure {
            code: "update.download".into(),
            message: "studio could not load the update".into(),
            why: "The download stopped after 12 of 31 MB.".into(),
            fix: "Check its connection, then try again.".into(),
        };
        let running = Updating::Running {
            share: Some(0.6),
            said: "Loading, 19 of 31 MB",
        };
        let list = [
            Versioned {
                is_this: true,
                ..machine("desk", "0.4.0", None)
            },
            Versioned {
                away: Some("2 days"),
                waits: Some("2 messages wait"),
                ..machine("laptop", "0.3.1", Some(Updating::Later))
            },
            Versioned {
                waits: Some("Rules of @shop wait"),
                ..machine("build-box", "0.3.1", None)
            },
            machine("station", "0.3.1", Some(running)),
            machine("studio", "0.3.0", Some(Updating::Failed(&failure))),
            Versioned {
                human: Some("Ann"),
                ..machine("tablet", "0.3.1", None)
            },
            Versioned {
                human: Some("Ann"),
                ..machine("phone-lab", "0.3.1", Some(Updating::Asked))
            },
        ];
        match kit::versions(ui, &list, "0.4.0", None) {
            Some(Chosen::All) => self.say("all"),
            Some(Chosen::Later) => self.say("later"),
            Some(Chosen::One(index)) => self.say(format!("one {}", list[index].name)),
            Some(Chosen::Ask(index)) => self.say(format!("ask {}", list[index].name)),
            None => {}
        }
    }

    fn above(&mut self, ctx: &Context) {
        if let Some((sheet, asking)) = &mut self.sheet {
            let (answer, is_left) = overlays::sheet(ctx, |ui| match sheet {
                Sheet::Change => change().show(ui, asking),
                Sheet::Leave => leaving().show(ui, asking),
            });
            let said = match (answer, *sheet) {
                (Some(Answer::Yes), Sheet::Change) => Some("yes"),
                (Some(Answer::Yes), Sheet::Leave) => Some("left"),
                (Some(Answer::No), _) => Some("no"),
                (Some(Answer::Later | Answer::Offer) | None, _) => None,
            };
            if answer.is_some() || is_left {
                self.sheet = None;
            }
            self.said.extend(said.map(String::from));
        }
        match self.undo.as_mut().and_then(|undo| undo.show(ctx)) {
            Some(Undone::Back) => {
                self.undo = None;
                self.say("undone");
            }
            Some(Undone::Kept) => self.undo = None,
            None => {}
        }
    }
}

fn one_agent(
    ui: &mut Ui,
    (glyph, tone): (&str, Tone),
    [title, address]: [&str; 2],
    end: impl FnOnce(&mut Ui),
) {
    let name = |ui: &mut Ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        kit::text(ui, title, theme::medium(theme::BODY), None);
        kit::faint(ui, address);
    };
    if theme::is_small(ui) {
        kit::line(ui, 20.0, name);
        ui.horizontal_wrapped(end);
        return;
    }
    kit::line(ui, 28.0, |ui| {
        name(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // The first one stays first.
            ui.allocate_ui_with_layout(
                eframe::egui::vec2(260.0, 28.0),
                Layout::left_to_right(Align::Center),
                end,
            );
        });
    });
}
