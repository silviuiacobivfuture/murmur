//! What a room is for: its texts with who wrote them, its language, and the
//! templates that bring all of it. None of it lets anything more pass, so it
//! changes at once.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Label;
use murmur_proto::{
    Language, MAX_DONE, MAX_PURPOSE, MAX_RULES, Request, RoomAsk, RoomPatch, RoomSettings, Sender,
    Status, Template,
};

use super::fields::{SELECT, setting, written};
use crate::{
    app::App,
    icons,
    kit::{self, Select, icon_button_if},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    kit::card(ui, |ui| {
        texts(app, ui, status);
        language(app, ui, now);
    });
    kit::card(ui, |ui| templates(app, ui, now));
}

fn texts(app: &mut App, ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    let room = status.room.as_ref().map_or("", Label::as_str);
    let fixed = super::room_page::fixed(app);
    let texts = [
        (
            &now.purpose,
            MAX_PURPOSE,
            [
                "Purpose",
                "What is it for?",
                "What this room is there for, in a few sentences. Each agent reads it.",
            ],
        ),
        (
            &now.done,
            MAX_DONE,
            [
                "Done means",
                "When is something finished?",
                "How an agent knows that work is finished.",
            ],
        ),
        (
            &now.rules,
            MAX_RULES,
            [
                "Rules",
                "None",
                "Every agent follows them. Write one on each line.",
            ],
        ),
    ];
    for (index, (text, most, words)) in texts.into_iter().enumerate() {
        let Some(typed) = written(ui, room, text, words, most, fixed.as_deref()) else {
            continue;
        };
        let mut patch = RoomPatch::default();
        match index {
            0 => patch.purpose = Some(typed),
            1 => patch.done = Some(typed),
            _ => patch.rules = Some(typed),
        }
        app.patch_room(Manage::Texts, patch);
    }
}

fn language(app: &mut App, ui: &mut Ui, now: &RoomSettings) {
    let fixed = super::room_page::fixed(app);
    let options = Language::ALL.map(|one| (one.name().to_owned(), String::new()));
    let current = Language::ALL.iter().position(|one| *one == now.language);
    let about = "The agents write their tasks in it";
    let chosen = setting(ui, "Language", about, |ui| {
        let select = Select {
            id: "language",
            name: "Language of the room",
            word: now.language.name(),
            width: SELECT,
            blocked: fixed.as_deref(),
        };
        select.show(ui, &options, current)
    });
    if let Some(language) = chosen.and_then(|chosen| Language::ALL.get(chosen)) {
        let patch = RoomPatch {
            language: Some(*language),
            ..RoomPatch::default()
        };
        app.patch_room(Manage::Texts, patch);
    }
}

fn templates(app: &mut App, ui: &mut Ui, now: &RoomSettings) {
    let all = app.loaded.templates().to_vec();
    let fixed = super::room_page::fixed(app);
    let options: Vec<_> = all
        .iter()
        .map(|one| {
            let about = text::one_line(&text::clean(&one.template.about), 200);
            (one.template.name.to_string(), about)
        })
        .collect();
    let about = "Brings purpose, rules and roles. It replaces the texts above.";
    let chosen = setting(ui, "Template", about, |ui| {
        let select = Select {
            id: "template",
            name: "Use a template",
            word: "Use a template",
            width: SELECT,
            blocked: fixed
                .as_deref()
                .or(all.is_empty().then_some("There are no templates")),
        };
        select.show(ui, &options, None)
    });
    if let Some(chosen) = chosen.and_then(|chosen| all.get(chosen)) {
        let ask = using(&chosen.template, now);
        app.overlay = Some(Overlay::AskFirst(Box::new(ask)));
    }
    for one in all.iter().filter(|one| !one.built_in) {
        let name = &one.template.name;
        kit::controls(ui, |ui| {
            kit::icon(ui, icons::FILE, theme::ICON_LIST, Tone::Plain);
            kit::right(ui, |ui| {
                let label = format!("Delete the template {name}");
                let blocked = app.model.blocked();
                if icon_button_if(ui, icons::TRASH, &label, blocked).clicked() {
                    app.overlay = Some(Overlay::AskFirst(Box::new(deleting(name))));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::text(ui, name.as_str(), theme::medium(theme::BODY), None);
                    kit::faint(ui, "yours");
                });
            });
        });
    }
}

fn using(template: &Template, now: &RoomSettings) -> AskFirst {
    let name = template.name.clone();
    let texts = [
        ("Purpose", &now.purpose),
        ("Done means", &now.done),
        ("Rules", &now.rules),
    ];
    let set = texts.iter().filter(|(_, text)| !text.text.is_empty());
    let lost: Vec<_> = set.map(|(name, _)| (*name).to_owned()).collect();
    let request = Request::Room(RoomAsk::UseTemplate {
        from: Sender::User,
        template: name.clone(),
    });
    AskFirst {
        effects: (!lost.is_empty()).then(|| ("This is replaced:".into(), lost)),
        rest: Some("agents, projects and messages."),
        is_danger: false,
        ..AskFirst::new(
            format!("Use the template {name}?"),
            "Use it",
            Manage::UseTemplate(name).into(),
            request,
        )
    }
}

fn deleting(name: &Label) -> AskFirst {
    let name = name.clone();
    AskFirst {
        rest: Some("rooms that began with it."),
        ..AskFirst::new(
            format!("Delete the template {name}?"),
            "Delete",
            Manage::DeleteTemplate(name.clone()).into(),
            Request::Room(RoomAsk::DeleteTemplate { name }),
        )
    }
}
