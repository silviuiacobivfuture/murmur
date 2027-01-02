//! What a room is for: its texts with who wrote them, its language, and the
//! templates that bring all of it. None of it lets anything more pass, so it
//! changes at once.

use eframe::egui::{Align, Layout, Ui};
use murmur_core::Label;
use murmur_proto::{
    ContextOf, Language, MAX_DONE, MAX_PURPOSE, Request, RoomAsk, RoomPatch, RoomSettings, Sender,
    Status, Template, TemplateInfo, Wishes,
};

use super::fields::{setting, written};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Select, icon_button_if},
    manage::Manage,
    overlays::{Overlay, ask_first::AskFirst, files::FilePicker, template_file},
    text,
    theme::{self, Tone},
};

pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    let now = &status.settings;
    kit::block(ui, |ui| {
        texts(app, ui, status);
        language(app, ui, now);
    });
    kit::block(ui, |ui| templates(app, ui, now));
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
    ];
    for (index, (text, most, words)) in texts.into_iter().enumerate() {
        let Some(typed) = written(ui, room, text, words, most, fixed.as_deref()) else {
            continue;
        };
        let mut patch = RoomPatch::default();
        match index {
            0 => patch.purpose = Some(typed),
            _ => patch.done = Some(typed),
        }
        app.patch_room(Manage::Texts, patch);
    }
    rules(app, ui, &now.rules.text);
}

/// They can be long, so they have an editor of their own.
fn rules(app: &mut App, ui: &mut Ui, rules: &str) {
    let rules = text::unmarked(rules);
    let lines: Vec<_> = rules.lines().filter(|one| !one.trim().is_empty()).collect();
    let mut about = match lines.is_empty() {
        true => "None".into(),
        false => lines[..lines.len().min(4)].join("\n"),
    };
    if lines.len() > 4 {
        let more = text::plural(lines.len() as u64 - 4, "more line", "more lines");
        about.push_str(&format!("\n{more}"));
    }
    let name = "Open the text for this room";
    let open = setting(ui, "Rules", &about, |ui| {
        ui.add(Button::new("Open the text").named(name)).clicked()
    });
    if open {
        app.open_text(ContextOf::Room, None);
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
            let about = text::plain_line(&one.template.about, 200);
            (one.template.name.to_string(), about)
        })
        .collect();
    let about = "Brings purpose, rules and roles. It replaces the texts above.";
    let chosen = setting(ui, "Template", about, |ui| {
        let select = Select {
            id: "template",
            name: "Use a template",
            word: "Use a template",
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
    files(app, ui, &all);
}

/// To keep one outside murmur, or to give it to somebody.
fn files(app: &mut App, ui: &mut Ui, all: &[TemplateInfo]) {
    let options: Vec<_> = all
        .iter()
        .map(|one| (one.template.name.to_string(), String::new()))
        .collect();
    let about = "No agent, machine, project or key is in the file. Read the texts before you \
                 share it.";
    let (chosen, adds) = setting(ui, "Templates as files", about, |ui| {
        let adds = Button::new("Add from a file").blocked(app.model.blocked());
        let select = Select {
            id: "template file",
            name: "Save a template as a file",
            word: "Save as a file",
            blocked: all.is_empty().then_some("There are no templates"),
        };
        // Beside the text it goes from the right, below it from the left.
        if ui.layout().prefer_right_to_left() {
            let adds = ui.add(adds).clicked();
            return (select.show(ui, &options, None), adds);
        }
        let chosen = select.show(ui, &options, None);
        (chosen, ui.add(adds).clicked())
    });
    if let Some(one) = chosen.and_then(|chosen| all.get(chosen)) {
        template_file::save(app, &one.template);
    }
    if adds {
        let picker = FilePicker::template(app.save_folder(), ui.ctx());
        app.overlay = Some(Overlay::Files(picker));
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
    let parts = template.parts().into_iter().map(|(title, lines)| {
        let lines = lines.iter().map(|line| text::clean(line)).collect();
        (title, lines)
    });
    AskFirst {
        parts: parts.collect(),
        effects: (!lost.is_empty()).then(|| ("This is replaced:".into(), lost)),
        also: (template.wishes != Wishes::default()).then_some((
            "Its settings:",
            "Each one waits for your yes in the Inbox. Until then it does not count.",
        )),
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
