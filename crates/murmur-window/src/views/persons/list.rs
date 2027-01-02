//! People in the list of chats, apart from agents.

use eframe::egui::{Id, Ui};
use murmur_proto::HumanInfo;

use super::state;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    looks::Whose,
    people::called,
    persons::Who,
    text,
    theme::{self, Palette, Tone},
};

/// Above the chats with agents, under their own heading.
pub fn rows(app: &mut App, ui: &mut Ui) {
    let wanted = app.talk.filter.trim().to_lowercase();
    let mut all = app.persons();
    all.retain(|human| called(human).to_lowercase().contains(&wanted));
    let last = |human: &HumanInfo| human.chat.as_ref().and_then(|chat| chat.last_at);
    all.sort_by_key(|human| std::cmp::Reverse(last(human)));
    let lost = lost(app);
    if all.is_empty() && lost.is_empty() {
        return;
    }
    kit::text(ui, "People", theme::medium(theme::SMALL), Some(Tone::Plain));
    for human in &all {
        row(app, ui, human);
    }
    for who in lost {
        lost_text(app, ui, &who);
    }
    ui.add_space(8.0);
}

/// Texts to somebody who is not in the room any more would be lost without a word.
fn lost(app: &App) -> Vec<Who> {
    let here = app.here();
    let drafts = app.persons.drafts.iter();
    let lost = drafts.filter(|((room, name), draft)| {
        *room == here && !draft.is_empty() && app.person(name).is_none()
    });
    lost.map(|(who, _)| who.clone()).collect()
}

fn lost_text(app: &mut App, ui: &mut Ui, who: &Who) {
    let Some(draft) = app.persons.drafts.get(who).cloned() else {
        return;
    };
    let words = format!(
        "{} is not in this room any more. Your text: {}",
        who.1,
        text::one_line(&draft.text, 80)
    );
    kit::sign(ui, icons::USER, &words, Tone::Warn);
    kit::small_controls(ui, |ui| {
        if ui.add(Button::new("Copy").small()).clicked() {
            app.talk.copy = Some(draft.text.clone());
        }
        if ui.add(Button::new("Discard").small()).clicked() {
            for file in &draft.files {
                app.given.drop_file(file);
            }
            app.persons.drafts.remove(who);
        }
    });
}

fn row(app: &mut App, ui: &mut Ui, human: &HumanInfo) {
    let chat = human.chat.clone().unwrap_or_default();
    let now = state(app, human);
    let title = called(human);
    let draft = human.name.clone().and_then(|name| {
        let draft = app.persons.drafts.get(&(app.here(), name))?;
        (!draft.is_empty()).then(|| format!("Draft: {}", text::one_line(&draft.text, 80)))
    });
    let mut about = vec![now.word.to_owned()];
    if chat.unread > 0 {
        about.push(format!("{} new", chat.unread));
    }
    about.extend(draft);
    let about = about.join(" · ");
    let name = format!("Open the chat with {title}, a person, {about}");
    let row = kit::Tall {
        id: Id::unique(("person", &title)),
        name: &name,
        glyph: None,
        leads: true,
    };
    let response = kit::tall_row(ui, &row, |ui| {
        ui.horizontal_top(|ui| {
            kit::who_icon(ui, Whose::Guest, theme::ICON_LIST);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let color = Palette::of(ui).guest;
                kit::text_in(ui, title.as_str(), theme::medium(theme::BODY), color);
                let tone = match chat.unread {
                    0 => Tone::Plain,
                    _ => Tone::Accent,
                };
                kit::text(ui, about, theme::regular(theme::SMALL), Some(tone));
            });
        });
    });
    if response.on_hover_text(now.about).clicked() {
        match &human.name {
            Some(name) => app.open_person(name.clone()),
            // Only an old room has such an owner.
            None => {
                let words = "This person has no name yet. Ask them to choose one";
                app.notices.done(words.into(), None);
            }
        }
    }
}
