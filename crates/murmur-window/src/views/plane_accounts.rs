//! The accounts in Plane that are connected: which ones, and which one this room uses.

use eframe::egui::{Key, Ui};
use murmur_proto::{AccountInfo, Failure, PlaneAsk, ProjectRef, Request};

use super::{changes::Facts, plane::in_words};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Answer, Ask, Asking, Button, Checked, Refused},
    overlays::{self, Next, Overlay},
    setup::{self, Setup, Tied},
    text::{clean, one_line, plural},
    theme::{self, Tone},
};

/// The question before an account goes, or before the room uses another one.
pub struct Sheet {
    what: What,
    asking: Asking,
}

enum What {
    Off(AccountInfo),
    /// `None`: none.
    Use(Option<AccountInfo>),
}

/// What the Human pressed at an account.
enum Pressed {
    Use,
    Key,
    Rename,
    Save(String),
    Cancel,
    Disconnect,
}

pub fn no_name() -> Refused {
    Refused {
        what: "Use small letters, digits and “-”".into(),
        why: "Such as shop or my-company.".into(),
        instead: None,
    }
}

/// What a change of the account of a room means.
pub(super) fn facts_of(address: &str, workspace: &str) -> Facts {
    if address.is_empty() {
        return Facts::new("Plane", None, "No account in this room")
            .means("Its agents get no more tasks. They stay in Plane.");
    }
    Facts::new("Plane", None, format!("{address}, {workspace}"))
        .means("Tasks are then read from there and written to it.")
}

pub(super) fn projects_of(projects: &[ProjectRef]) -> Facts {
    let keys: Vec<_> = projects.iter().map(|one| clean(&one.key)).collect();
    let after = match keys.is_empty() {
        true => "Only those of its agents".into(),
        false => keys.join(", "),
    };
    Facts::new("Projects of the room", None, after)
        .means("The lead and the agents see the tasks in them.")
}

/// Accounts are connected, and this room uses none.
pub fn unused(ui: &mut Ui, is_known: bool) {
    kit::block(ui, |ui| {
        let words = "This room uses no account";
        kit::badge(ui, icons::CIRCLE_DASHED, words, Tone::Plain);
        kit::note(
            ui,
            match is_known {
                true => {
                    "So its agents get no tasks. Choose one of your accounts below, or connect \
                     another one."
                }
                false => "Looking which accounts you have.",
            },
        );
    });
}

pub fn show(app: &mut App, ui: &mut Ui, all: Option<&Result<Vec<AccountInfo>, Failure>>) {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        kit::section_title(ui, "Your accounts", |_| {});
        match all {
            Some(Ok(all)) => {
                for one in all {
                    let pressed = kit::block(ui, |ui| account(app, ui, one));
                    if let Some(pressed) = pressed {
                        act(app, ui, one, pressed);
                    }
                }
            }
            Some(Err(failure)) => overlays::failure_lines(ui, failure),
            None => {}
        }
        let add = Button::new("Connect another account").icon(icons::PLUS);
        if ui.add(add.blocked(app.model.blocked())).clicked() {
            app.board.setup = Setup::another();
        }
        kit::note(
            ui,
            "An account can be on another server. A room uses one account, and all projects of \
             the room are of that one.",
        );
    });
}

fn account(app: &mut App, ui: &mut Ui, one: &AccountInfo) -> Option<Pressed> {
    ui.spacing_mut().item_spacing.y = 6.0;
    ui.horizontal_wrapped(|ui| {
        kit::text(ui, one.name.as_str(), theme::bold(theme::BODY), None);
        if one.here {
            kit::badge(ui, icons::CHECK, "In this room", Tone::Good);
        }
    });
    let person = one_line(&one.account.name, 60);
    kit::note(
        ui,
        format!("{}/{}, as {person}", one.address, one.workspace),
    );
    let rooms: Vec<_> = one.rooms.iter().map(ToString::to_string).collect();
    kit::note(
        ui,
        match rooms.is_empty() {
            true => "No room on this machine uses it".into(),
            false => format!("Used in {}", in_words(&rooms)),
        },
    );
    kit::note(ui, format!("The key is on {}", in_words(&one.machines)));
    if let Some(problem) = &one.problem {
        overlays::failure_lines(ui, problem);
    }
    let blocked = app.model.blocked();
    let rename = app.board.setup.rename.as_mut();
    if let Some((_, typed)) = rename.filter(|(id, _)| *id == one.id) {
        return new_name(ui, typed, blocked);
    }
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        let mut button = |word: &str, is_wanted: Option<bool>, what: Pressed| {
            let named = format!("{word}: {}", one.name);
            let button = Button::new(word).named(&named).blocked(blocked);
            let button = match is_wanted {
                Some(true) => button.primary(),
                Some(false) => button.danger(),
                None => button,
            };
            if ui.add(button).clicked() {
                pressed = Some(what);
            }
        };
        if !one.here {
            button("Use in this room", None, Pressed::Use);
        }
        let is_lost = one.problem.is_some().then_some(true);
        button("New key", is_lost, Pressed::Key);
        button("Rename", None, Pressed::Rename);
        button("Disconnect", Some(false), Pressed::Disconnect);
    });
    pressed
}

/// The field for another name of an account.
const RENAME: &str = "plane rename";

fn new_name(ui: &mut Ui, typed: &mut String, blocked: Option<&str>) -> Option<Pressed> {
    let is_name = typed.trim().parse::<murmur_core::Label>().is_ok();
    let wrong = (!is_name).then(no_name);
    let field = Checked::new(RENAME, "The new name")
        .help(Some("It is the same on all your machines."))
        .refused(wrong.as_ref())
        .show(ui, typed);
    let entered = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    if entered && !is_name {
        // Enter takes the focus away, also when the name is refused.
        field.request_focus();
    }
    let mut pressed = None;
    ui.horizontal_wrapped(|ui| {
        let what = wrong.as_ref().map(|wrong| wrong.what.as_str());
        let save = Button::new("Save").primary().blocked(blocked.or(what));
        if ui.add(save).clicked() || entered && is_name && blocked.is_none() {
            pressed = Some(Pressed::Save(typed.trim().to_owned()));
        }
        if ui.add(Button::new("Cancel")).clicked() {
            pressed = Some(Pressed::Cancel);
        }
    });
    pressed
}

fn act(app: &mut App, ui: &Ui, one: &AccountInfo, pressed: Pressed) {
    let has_plane = app.model.status.as_ref().is_some_and(|s| s.plane.is_some());
    match pressed {
        Pressed::Use if has_plane => app.overlay = Some(Sheet::use_here(Some(one.clone()))),
        Pressed::Use => choose(app, Some(one)),
        Pressed::Key => {
            let of = Some(one.clone());
            app.board.setup = Setup::key_for(&one.address, &one.workspace, of);
        }
        Pressed::Rename => {
            app.board.setup.rename = Some((one.id.clone(), one.name.to_string()));
            kit::focus_checked(ui, RENAME);
        }
        Pressed::Save(name) => {
            app.board.setup.rename = None;
            if let Ok(name) = name.parse::<murmur_core::Label>() {
                let ask = PlaneAsk::Rename {
                    account: one.id.clone(),
                    name: name.clone(),
                };
                app.act(Action::Plane(Tied::Name(name)), Request::Plane(ask));
            }
        }
        Pressed::Cancel => app.board.setup.rename = None,
        Pressed::Disconnect => {
            app.overlay = Some(Overlay::Plane(Box::new(Sheet {
                what: What::Off(one.clone()),
                asking: Asking::default(),
            })));
        }
    }
}

fn choose(app: &mut App, one: Option<&AccountInfo>) {
    let ask = PlaneAsk::Use {
        account: one.map(|one| one.id.clone()),
    };
    let tied = Tied::Use(one.map(|one| one.name.clone()));
    app.act(Action::Plane(tied), Request::Plane(ask));
}

impl Sheet {
    pub fn use_here(one: Option<AccountInfo>) -> Overlay {
        Overlay::Plane(Box::new(Self {
            what: What::Use(one),
            asking: Asking::default(),
        }))
    }

    /// What it does, before it happens.
    pub fn show(&mut self, app: &mut App, ui: &mut Ui) -> Next {
        let status = app.model.status.clone();
        let plane = status.as_ref().and_then(|status| status.plane.as_ref());
        let mut unsent = plane.map_or(0, |plane| plane.unsent);
        let mut lines: Vec<String> = Vec::new();
        let (title, yes, rest) = match &self.what {
            What::Off(one) => {
                lines.push(
                    "The key is deleted on all your machines. One that is off now deletes it \
                     once it is back."
                        .into(),
                );
                if !one.rooms.is_empty() {
                    let rooms: Vec<_> = one.rooms.iter().map(ToString::to_string).collect();
                    lines.push(format!(
                        "The agents in {} get no more tasks, and the list there is empty.",
                        in_words(&rooms)
                    ));
                }
                if !one.here {
                    unsent = 0;
                }
                let page = setup::page(&one.address, "settings/profile/api-tokens");
                let rest = format!(
                    "all tasks stay in Plane, as they are. Agents keep their projects. Delete \
                     the key in Plane too: {page}"
                );
                (format!("Disconnect {}?", one.name), "Disconnect", rest)
            }
            What::Use(one) => {
                let is_same = one.as_ref().is_none_or(|one| {
                    plane.is_some_and(|now| {
                        (&now.address, &now.workspace) == (&one.address, &one.workspace)
                    })
                });
                lines.push(match one {
                    Some(_) => "The tasks of this room are those of that account.".into(),
                    None => "The agents of this room get no more tasks.".into(),
                });
                lines.push(match is_same {
                    true => "Its agents keep their projects.".into(),
                    false => "Its agents lose their projects, and you choose new ones.".into(),
                });
                let rest = "all tasks stay in Plane, as they are.".to_owned();
                match one {
                    Some(one) => (format!("Use {} in this room?", one.name), "Use it", rest),
                    None => ("Use no account in this room?".into(), "Use none", rest),
                }
            }
        };
        if unsent > 0 {
            let changes = plural(unsent as u64, "change", "changes");
            let are = if unsent == 1 { "is" } else { "are" };
            lines.push(format!(
                "{changes} that Plane does not have yet {are} lost."
            ));
        }
        let lines: Vec<_> = lines.iter().map(String::as_str).collect();
        let ask = Ask {
            title: &title,
            effects: &[("From then on:", &lines)],
            rest: Some(&rest),
            yes,
            is_danger: matches!(self.what, What::Off(_)),
            blocked: app.model.blocked(),
            ..Ask::default()
        };
        match ask.show(ui, &mut self.asking) {
            None => return Next::Stay,
            Some(Answer::Yes) => {}
            Some(_) => return Next::Close,
        }
        match &self.what {
            What::Use(one) => choose(app, one.as_ref()),
            What::Off(one) => {
                let ask = PlaneAsk::Disconnect {
                    account: Some(one.id.clone()),
                };
                let tied = Tied::Off(one.name.clone());
                app.act(Action::Plane(tied), Request::Plane(ask));
            }
        }
        Next::Close
    }
}
