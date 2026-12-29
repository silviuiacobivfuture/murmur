//! One team: what it is for, its members and what they do, how much passes
//! between them without the Human, and its tasks. What is only a text or a role
//! changes at once. What lets more pass is shown first, see `App::propose`.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::{Address, Label, Policy, Recipient};
use murmur_proto::{
    ApprovalOf, Author, Change, Language, MAX_DONE, MAX_PURPOSE, MAX_RULES, Request, Status,
    TeamInfo, TeamPatch, TeamSettings, Written,
};

use super::{team_members, team_tasks};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Edited, Entry, Part, Refused, Select, ValueRow, icon_button},
    look,
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, rename::Rename},
    text,
    theme::{self, Palette},
};

const PARTS: [(&str, &str, &str); 4] = [
    ("about", icons::FILE, "What it is for"),
    ("members", icons::USERS_THREE, "Members"),
    ("approvals", icons::HAND_PALM, "Approvals"),
    ("tasks", icons::CHECKS, "Tasks"),
];

pub fn show(app: &mut App, ui: &mut Ui, status: &Status, team: &TeamInfo) {
    let to = Recipient::Team(team.name.clone());
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            menu(app, ui, team);
            let message = Button::new("Message").icon(icons::CHAT_TEXT).primary();
            if ui.add(message).clicked() {
                app.open(to.clone());
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                kit::text(ui, to.to_string(), theme::bold(theme::TITLE), None);
            });
        });
    });
    // A daemon of 0.3 knows only the members.
    let now = team.settings.clone().unwrap_or_default();
    let parts = PARTS.map(|(id, glyph, title)| Part { id, glyph, title });
    kit::sections(ui, &to.to_string(), &parts, |ui, part| {
        kit::card(ui, |ui| match part {
            "about" => about(app, ui, team, &now),
            "members" => team_members::show(app, ui, team, &now),
            "approvals" => approvals(app, ui, team, &now),
            _ => team_tasks::show(app, ui, status, team, &now),
        });
    });
}

fn about(app: &mut App, ui: &mut Ui, team: &TeamInfo, now: &TeamSettings) {
    let texts = [
        (
            "Purpose",
            &now.purpose,
            MAX_PURPOSE,
            "What is it for?",
            "What this team is there for, in a few sentences. Each member reads it.",
        ),
        (
            "Done means",
            &now.done,
            MAX_DONE,
            "When is something finished?",
            "How a member knows that work is finished.",
        ),
        (
            "Rules",
            &now.rules,
            MAX_RULES,
            "None",
            "What every member keeps to. One on each line.",
        ),
    ];
    for (name, written, most, none, help) in texts {
        let Some(typed) = written_row(app, ui, team, written, [name, none, help], most) else {
            continue;
        };
        let mut patch = TeamPatch::default();
        match name {
            "Purpose" => patch.purpose = Some(typed),
            "Done means" => patch.done = Some(typed),
            _ => patch.rules = Some(typed),
        }
        app.patch_team(&team.name, patch);
    }
    let options = Language::ALL.map(|one| (one.name().to_owned(), String::new()));
    let current = Language::ALL.iter().position(|one| *one == now.language);
    let about = "In which the members write";
    let chosen = setting(ui, "Language", about, |ui| {
        let select = Select {
            id: "language",
            name: &format!("Language of @{}", team.name),
            word: now.language.name(),
            width: SELECT,
            blocked: app.model.blocked(),
        };
        select.show(ui, &options, current)
    });
    if let Some(language) = chosen.and_then(|chosen| Language::ALL.get(chosen)) {
        let patch = TeamPatch {
            language: Some(*language),
            ..TeamPatch::default()
        };
        app.patch_team(&team.name, patch);
    }
}

/// Room for the word of a menu.
pub const SELECT: f32 = 172.0;

/// Returns what the text is from now on, if it was changed.
fn written_row(
    app: &App,
    ui: &mut Ui,
    team: &TeamInfo,
    written: &Written,
    [name, none, help]: [&str; 3],
    most: usize,
) -> Option<String> {
    let machine = written.machine.as_ref().map_or("", Label::as_str);
    let writer = written.by.as_ref().map(|by| match by {
        Author::Human => "Written by you".into(),
        Author::Somebody => format!("Changed on {machine}"),
        Author::Agent(agent) => format!("Written by {agent}@{machine}"),
    });
    let about = writer.map(|writer| format!("{writer}, {}", text::when(written.at, text::now())));
    let before = written.before.as_ref();
    let before = before.filter(|before| **before != written.text);
    let shown = text::clean(&written.text);
    let id = format!("{} {name}", team.name);
    let row = ValueRow {
        none: Some(none),
        about: about.as_deref(),
        back: before.map(|_| "Put back"),
        help: Some(help),
        is_long: true,
        blocked: app.model.blocked(),
        ..ValueRow::new(&id, name, &shown)
    };
    let check = |typed: &str| {
        let count = typed.chars().count();
        (count > most).then(|| Refused {
            what: format!("At most {most} characters, not {count}"),
            why: String::new(),
            instead: None,
        })
    };
    match row.show(ui, check)? {
        Edited::Saved(typed) => Some(typed),
        Edited::Back => before.cloned(),
    }
}

/// What can be set, with what it means now, and beside or below it a control.
pub fn setting<R>(ui: &mut Ui, name: &str, about: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    let words = |ui: &mut Ui| {
        ui.spacing_mut().item_spacing.y = 2.0;
        kit::text(ui, name, theme::medium(theme::BODY), None);
        if !about.is_empty() {
            let font = theme::regular(theme::SMALL);
            let color = Palette::of(ui).soft;
            let about = eframe::egui::RichText::new(about).font(font).color(color);
            ui.add(eframe::egui::Label::new(about).wrap());
        }
    };
    if theme::is_small(ui) {
        ui.scope(words);
        return kit::controls(ui, control);
    }
    // As high as its words need beside the control.
    let font = theme::regular(theme::SMALL);
    let width = (ui.available_width() - SELECT - 24.0).max(80.0);
    let color = Palette::of(ui).soft;
    let lines = ui.painter().layout(about.to_owned(), font, color, width);
    let height = (24.0 + lines.size().y).max(theme::control(ui));
    kit::line(ui, height, |ui| {
        kit::right(ui, |ui| {
            let made = control(ui);
            ui.add_space(12.0);
            ui.with_layout(Layout::top_down(Align::Min), words);
            made
        })
    })
}

/// The first choice sets nothing, with its name and meaning in `none`.
pub fn approval_menu(
    app: &mut App,
    ui: &mut Ui,
    (name, width): (&str, f32),
    current: Option<Policy>,
    none: (&str, &str),
    of: ApprovalOf<Address, Label>,
) {
    let policies = [
        None,
        Some(Policy::Ask),
        Some(Policy::Auto),
        Some(Policy::Inbox),
        Some(Policy::Block),
    ];
    let options = policies.map(|policy| match policy {
        None => (none.0.to_owned(), none.1.to_owned()),
        Some(policy) => {
            let about = look::explain_policy(policy);
            (look::policy(policy).word.into(), about.to_owned())
        }
    });
    let word = current.map(|policy| look::policy(policy).word);
    let select = Select {
        id: "approval",
        name,
        word: word.as_deref().unwrap_or(none.0),
        width,
        blocked: app.model.blocked(),
    };
    let now = policies.iter().position(|policy| *policy == current);
    if let Some(policy) = select
        .show(ui, &options, now)
        .map(|chosen| policies[chosen])
    {
        app.propose(Change::Approval { of, policy });
    }
}

fn approvals(app: &mut App, ui: &mut Ui, team: &TeamInfo, now: &TeamSettings) {
    let about = now.approval.map_or(
        "Not set: each agent's own setting counts.",
        look::explain_policy,
    );
    setting(ui, "Between members", about, |ui| {
        let name = format!("Approvals between members of @{}", team.name);
        let none = ("Not set", "Each agent's own setting counts.");
        let of = ApprovalOf::Team(team.name.clone());
        approval_menu(app, ui, (&name, SELECT), now.approval, none, of);
    });
    kit::note(
        ui,
        "This is only for messages between members. More freedom needs your PIN, and you see \
         first what would pass.",
    );
}

fn menu(app: &mut App, ui: &mut Ui, team: &TeamInfo) {
    let name = &team.name;
    let blocked = app.model.blocked();
    let entries = [
        Entry {
            glyph: icons::PENCIL_SIMPLE,
            name: "Rename",
            about: "Messages and settings stay with it.",
            blocked,
        },
        Entry {
            glyph: icons::FILE,
            name: "Save as a template",
            about: "Its texts and roles, for another team.",
            blocked,
        },
        Entry {
            glyph: icons::TRASH,
            name: "Delete",
            about: "Its agents and messages stay.",
            blocked,
        },
    ];
    let label = format!("More for @{name}");
    app.overlay = match kit::action_menu(ui, "team menu", &label, &entries) {
        Some(0) => Some(Overlay::Rename(Rename::team(team))),
        Some(1) => Some(Overlay::Rename(Rename::template(team))),
        Some(_) => Some(Overlay::AskFirst(Box::new(deleting(name)))),
        None => return,
    };
}

fn deleting(team: &Label) -> AskFirst {
    let lines = vec!["Purpose, rules, roles and approvals of the team".to_owned()];
    let patch = TeamPatch {
        deleted: true,
        ..TeamPatch::default()
    };
    let request = Request::Team(murmur_proto::TeamAsk::Change {
        from: murmur_proto::Sender::User,
        team: team.clone(),
        patch,
        why: String::new(),
    });
    AskFirst {
        effects: Some(("This is lost:".into(), lines)),
        rest: Some("its agents, and the messages."),
        ..AskFirst::new(
            format!("Delete @{team}?"),
            "Delete the team",
            Manage::Texts(team.clone()).into(),
            request,
        )
    }
}
