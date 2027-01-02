//! Chats with people: their part of the list, and one of them. Each place says that this
//! is a person, with a word, a sign and a colour, so that nobody takes it for an agent.

mod list;
mod write;

pub use self::list::rows;

use eframe::egui::{CornerRadius, Frame, Margin, RichText, ScrollArea, Ui, vec2};
use murmur_core::Label;
use murmur_proto::{HumanInfo, PersonChat, PersonLine, PersonState};

use super::{conversations, file_line, humans, message, messages, painted};
use crate::{
    app::{App, View},
    icons,
    kit::{self, Button, icon_button},
    looks::Whose,
    overlays::{Overlay, confirm::Confirm, wish::WishSheet},
    text,
    theme::{self, Palette, Tone},
};

/// How much of the colour the ground of the line has.
const GROUND: f32 = 0.12;
/// The most that a picture takes up.
const PICTURE: eframe::egui::Vec2 = vec2(420.0, 260.0);

/// How a person is: what the Human should know before they write.
pub struct State {
    glyph: &'static str,
    pub word: &'static str,
    tone: Tone,
    pub about: &'static str,
}

pub fn state(app: &App, human: &HumanInfo) -> State {
    let chat = human.chat.clone().unwrap_or_default();
    let (glyph, word, tone, about) = if chat.is_blocked {
        (
            icons::PROHIBIT,
            "Blocked by you",
            Tone::Warn,
            "What they write waits. You see it if you take their messages again",
        )
    } else if chat.is_outdated {
        (
            icons::WARNING,
            "Needs an update",
            Tone::Warn,
            "Their murmur is too old to show your message. They see it after they update murmur",
        )
    } else if humans::is_there(app, human) {
        (
            icons::CHECK_CIRCLE,
            "Online",
            Tone::Good,
            "One of their machines is connected",
        )
    } else {
        (
            icons::WIFI_SLASH,
            "Not reachable",
            Tone::Plain,
            "A message waits and arrives when one of their machines is back",
        )
    };
    State {
        glyph,
        word,
        tone,
        about,
    }
}

/// Beside the list where there is room, as the chats with agents.
pub fn show(app: &mut App, ui: &mut Ui) {
    match app.is_split() {
        true => conversations::beside(app, ui, open),
        false => open(app, ui),
    }
}

fn open(app: &mut App, ui: &mut Ui) {
    let name = app.persons.open.clone();
    let Some(human) = name.as_ref().and_then(|name| app.person(name)) else {
        let title = match &name {
            Some(name) => format!("{name} is not in this room any more"),
            None => "Choose a person".into(),
        };
        let help = "They left the room or have another name now. Chats shows who is there.";
        kit::empty(ui, icons::USER, &title, help);
        ui.vertical_centered(|ui| {
            if ui.add(Button::new("Chats").primary()).clicked() {
                app.go(View::Messages);
            }
        });
        return;
    };
    let Some(name) = name else {
        return;
    };
    let chat = human.chat.clone().unwrap_or_default();
    head(app, ui, &human, &name, &chat);
    sign_line(ui, &name);
    kit::foot(ui, "composer", |ui| match chat.is_blocked {
        true => blocked(app, ui, &name),
        false => write::show(app, ui, &human, &name),
    });
    let shown = ScrollArea::vertical()
        .id_salt(("person", &name))
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;
            ui.set_max_width(ui.available_width() - 10.0);
            ui.add_space(4.0);
            lines(app, ui, &name);
        });
    let end = shown.content_size.y - shown.inner_rect.height();
    let is_at_end = shown.state.clamped_offset().y >= end - 24.0;
    let is_looked_at = ui.input(|input| input.focused) && app.overlay.is_none();
    let who = (app.here(), name.clone());
    let is_loaded = app.persons.said(&who).is_some_and(|said| said.is_loaded);
    if is_at_end && is_looked_at && is_loaded {
        app.see_person(&name);
    }
}

fn head(app: &mut App, ui: &mut Ui, human: &HumanInfo, name: &Label, chat: &PersonChat) {
    let now = state(app, human);
    kit::controls(ui, |ui| {
        if icon_button(ui, icons::ARROW_LEFT, "Back").clicked() {
            app.go_back();
        }
        kit::right(ui, |ui| {
            if !chat.is_blocked {
                let named = format!("Ask {name} for an agent");
                let ask = Button::new("Ask for an agent")
                    .named(&named)
                    .icon(icons::ROBOT);
                let ask = ask.icon_only().tip("Ask for an agent");
                if ui.add(ask.blocked(app.model.blocked())).clicked() {
                    app.overlay = Some(WishSheet::ask(name));
                }
                let named = format!("Block {name}");
                let block = Button::new("Block").named(&named).icon(icons::PROHIBIT);
                let block = block.icon_only().tip("Get no message from them any more");
                if ui.add(block.blocked(app.model.blocked())).clicked() {
                    let (action, request) = App::block_person(name, true);
                    app.overlay = Some(Overlay::Confirm(Confirm::act(
                        format!("Block {name}?"),
                        format!(
                            "You get no message from {name} any more, and they are not told. \
                             They stay in the room. You can change this at any time."
                        ),
                        "Block",
                        action,
                        request,
                    )));
                }
            }
            let across = eframe::egui::Layout::left_to_right(eframe::egui::Align::Center);
            ui.with_layout(across, |ui| {
                kit::who_icon(ui, Whose::Guest, theme::ICON_CARD);
                let color = Palette::of(ui).guest;
                kit::text_in(ui, name.as_str(), theme::bold(theme::PAGE), color);
            });
        });
    });
    let machines: Vec<_> = human.machines.iter().map(Label::as_str).collect();
    let words = format!("{} · {}", now.word, machines.join(", "));
    kit::indented(ui, theme::control(ui) + 4.0, |ui| {
        kit::badge(ui, now.glyph, &words, now.tone).on_hover_text(now.about)
    });
}

/// Above everything else: that this is no agent.
fn sign_line(ui: &mut Ui, name: &Label) {
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.page.lerp_to_gamma(p.guest, GROUND))
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                kit::who_icon(ui, Whose::Guest, theme::ICON);
                let words =
                    format!("{name} is a person. Only you two see this chat. No agent gets it.");
                let words = RichText::new(words).font(theme::medium(theme::SMALL));
                ui.add(eframe::egui::Label::new(words.color(p.guest)).wrap());
            });
        });
}

fn blocked(app: &mut App, ui: &mut Ui, name: &Label) {
    kit::well(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::note(
            ui,
            format!("You blocked {name}. You get nothing from them, and they are not told."),
        );
        let again = Button::new("Take messages again").primary();
        if ui.add(again.blocked(app.model.blocked())).clicked() {
            let (action, request) = App::block_person(name, false);
            app.act(action, request);
        }
    });
}

fn lines(app: &mut App, ui: &mut Ui, name: &Label) {
    let who = (app.here(), name.clone());
    let Some(said) = app.persons.said(&who) else {
        return kit::loading(ui, "Loading messages");
    };
    let (all, more, fresh) = (said.lines.clone(), said.more, said.fresh);
    let (is_loaded, failure) = (said.is_loaded, said.failure.clone());
    if let Some(failure) = &failure {
        let words = text::clean(&failure.message);
        let words = format!("The newest messages did not load: {words}");
        kit::sign(ui, icons::WARNING_CIRCLE, &words, Tone::Bad);
        if ui.add(Button::new("Try again").small()).clicked() {
            app.persons.retry(&who);
        }
    }
    if more {
        let earlier = Button::new("Load earlier messages").small();
        if ui.add(earlier.blocked(app.model.blocked())).clicked() {
            app.persons.older(&who);
        }
    }
    if all.is_empty() {
        match (is_loaded, &failure) {
            (true, _) => kit::empty(
                ui,
                icons::CHAT_TEXT,
                &format!("No messages with {name} yet"),
                &format!("Write below. {name} gets it on all their machines."),
            ),
            (false, None) => kit::loading(ui, "Loading messages"),
            (false, Some(_)) => {}
        }
    }
    for line in all.iter().rev() {
        if let Some((_, count)) = fresh.filter(|(first, _)| *first == line.id) {
            let words = format!("{count} new");
            kit::text(ui, words, theme::medium(theme::SMALL), Some(Tone::Accent));
        }
        ui.push_id(("said", line.id), |ui| one(app, ui, name, line, &all));
    }
    ui.add_space(4.0);
}

fn mark(state: PersonState) -> (&'static str, &'static str, &'static str) {
    match state {
        PersonState::Waits => (
            icons::HOURGLASS,
            "Not there yet",
            "None of their machines has it yet. It arrives by itself",
        ),
        PersonState::Arrived => (icons::CHECK, "Delivered", "It is on a machine of theirs"),
        PersonState::Read => (icons::CHECK_CIRCLE, "Read", "They looked at it"),
    }
}

fn one(app: &mut App, ui: &mut Ui, name: &Label, line: &PersonLine, all: &[PersonLine]) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let whose = match line.is_yours {
        true => Whose::Me,
        false => Whose::Guest,
    };
    let time = line.at.millis;
    if !line.is_yours {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            kit::who_icon(ui, whose, theme::ICON);
            let color = whose.color(&Palette::of(ui));
            kit::text_in(ui, name.as_str(), theme::medium(theme::SMALL), color);
            kit::faint(ui, format!("on {}", line.machine));
        });
    }
    let answered = line.reply_to.map(|id| {
        let found = all.iter().find(|one| one.id == id);
        found.map_or("An earlier message".into(), start)
    });
    // Files need all of the room.
    let words = match line.attachments.is_empty() && answered.is_none() {
        true => line.text.as_str(),
        false => "",
    };
    let (mut goes, mut wish) = (None, None);
    message::bubble(ui, words, 48.0, (whose, line.is_yours), |ui| {
        if let Some(answered) = &answered {
            kit::faint(ui, format!("Answers: {answered}"));
        }
        if !line.text.trim().is_empty() {
            goes = painted::show(app, ui, &line.text, "");
        }
        for (index, file) in line.attachments.iter().enumerate() {
            let shown = ui.push_id(index, |ui| file_line::show(app, ui, file, PICTURE));
            wish = shown.inner.map(|wish| (wish, index)).or(wish);
        }
    });
    if let Some(goes) = goes {
        painted::go(app, ui, goes);
    }
    match wish {
        Some((file_line::Wish::Open, index)) => app.view_files(&line.attachments, index, None),
        Some((file_line::Wish::Save, index)) => messages::save(app, &line.attachments[index]),
        Some((file_line::Wish::Remove, _)) | None => {}
    }
    kit::small_controls(ui, |ui| {
        let when = text::when(time, text::now());
        kit::faint(ui, when).on_hover_text(text::exact(time));
        if line.is_yours {
            let (glyph, word, about) = mark(line.state);
            kit::badge(ui, glyph, word, Tone::Plain).on_hover_text(about);
        }
        let reply = Button::new("Reply").icon(icons::ARROW_BEND_UP_LEFT).small();
        if ui.add(reply.icon_only().tip("Reply")).clicked() {
            let who = (app.here(), name.clone());
            let draft = app.persons.drafts.entry(who).or_default();
            draft.reply = Some((line.id, start(line)));
            app.persons.focus = true;
        }
        if !line.text.trim().is_empty() {
            let copy = Button::new("Copy the text").icon(icons::COPY).small();
            if ui.add(copy.icon_only().tip("Copy the text")).clicked() {
                app.talk.copy = Some(line.text.clone());
            }
        }
    });
}

/// What a message is called where another one answers it.
fn start(line: &PersonLine) -> String {
    match text::one_line(&line.text, 80) {
        empty if empty.is_empty() => text::plural(line.attachments.len() as u64, "file", "files"),
        words => words,
    }
}
