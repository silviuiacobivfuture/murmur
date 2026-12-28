//! Messages that wait for the Human's answer.

use eframe::egui::{Align, Key, Label, Layout, RichText, ScrollArea, Ui};
use murmur_proto::{Item, MAX_HOPS, Message};

use super::{
    cards, dialogs, orchestrator, questions, takeovers,
    waiting::{self, is_answering, writer},
};
use crate::{
    app::App,
    icons,
    kit::{self, Button, Field},
    look, text,
    theme::{self, Palette, Tone},
    threads,
};

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(status) = app.model.status.clone() else {
        return;
    };
    let items = &status.approvals;
    let about = match items.len() {
        0 => String::new(),
        1 => "1 message is waiting for you".into(),
        count => format!("{count} messages are waiting for you"),
    };
    let questions_open = status.questions.len() + cards::waiting(&status);
    let about = match (questions_open, about.is_empty()) {
        (0, _) => about,
        (count, true) => text::plural(count as u64, "question", "questions"),
        (count, false) => {
            let asked = text::plural(count as u64, "question", "questions");
            format!("{about}, and {asked}")
        }
    };
    super::header(ui, "Approvals", &about, |_| {});
    let has_cards =
        !status.role_requests.is_empty() || orchestrator::is_shown(&status) || dialogs::any(app);
    if items.is_empty() && status.questions.is_empty() && !has_cards {
        kit::empty(
            ui,
            icons::SHIELD_CHECK,
            "Nothing needs your approval",
            "Messages between agents wait here if the receiving agent's policy is Ask, whichever \
             machine it is on, and so do questions from your agents. You can change policies \
             under Settings.",
        );
        return;
    }
    let mut answer = None;
    kit::column(ui, "approvals", theme::WIDEST, |ui| {
        takeovers::cards(app, ui);
        orchestrator::cards(app, ui);
        dialogs::cards(app, ui);
        questions::cards(app, ui, &status.questions);
        if items.is_empty() {
            return;
        }
        let next = items
            .iter()
            .find(|item| !is_answering(app, item))
            .map(|item| item.id);
        for item in items {
            if let Some(message) = threads::message(item) {
                let mut note = app.talk.notes.remove(&item.id).unwrap_or_default();
                kit::card(ui, |ui| {
                    let first = next == Some(item.id);
                    if let Some(allow) = request(app, ui, item, message, first, &mut note) {
                        answer = Some((item, message, allow));
                    }
                });
                if !note.is_empty() {
                    app.talk.notes.insert(item.id, note);
                }
                ui.add_space(4.0);
            }
        }
        kit::note(
            ui,
            "To stop being asked, set the receiving agent's policy to Auto under Settings. \
             Messages from your other agents then reach it at once, and can start work \
             before you have read them.",
        );
    });
    let key = |key| {
        !app.typing
            && app.overlay.is_none()
            && ui.input(|i| i.modifiers.is_none() && i.key_pressed(key))
    };
    if answer.is_none()
        && let Some(item) = items.iter().find(|item| !is_answering(app, item))
        && let Some(message) = threads::message(item)
        && app.model.is_online()
    {
        if key(Key::A) {
            answer = Some((item, message, true));
        } else if key(Key::D) {
            answer = Some((item, message, false));
        }
    }
    if let Some((item, message, allow)) = answer {
        waiting::decide(app, item, message, allow);
    }
}

/// Who asks, and for whom, must be readable in full before it is allowed.
fn party(ui: &mut Ui, name: &str, title: String, about: &str) {
    kit::labelled(ui, name, |ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = RichText::new(title).font(theme::bold(theme::BODY));
            ui.add(Label::new(title).wrap());
            if !about.is_empty() {
                kit::details(ui, about);
            }
        });
    });
}

fn request(
    app: &App,
    ui: &mut Ui,
    item: &Item,
    message: &Message,
    first: bool,
    note: &mut String,
) -> Option<bool> {
    let mut answer = None;
    let now = text::now();
    let to = app.model.names.receiver(message);
    ui.push_id(item.id, |ui| {
        for (name, title, address) in [
            (
                "From",
                writer(app, item, message),
                app.model.names.author(item, message).map(|a| a.to_string()),
            ),
            ("To", app.model.title(&to), Some(to.to_string())),
        ] {
            if theme::is_small(ui) {
                let mut about = address.unwrap_or_default();
                if let (Some(team), "To") = (&message.team, name) {
                    about += &format!(" through @{team}");
                }
                party(ui, name, title, about.trim());
                continue;
            }
            ui.horizontal(|ui| {
                ui.set_height(20.0);
                kit::label(ui, name);
                kit::right(ui, |ui| {
                    if name == "From" {
                        kit::faint(ui, text::when(item.timestamp.millis, now))
                            .on_hover_text(text::exact(item.timestamp.millis));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::text(ui, title, theme::bold(theme::BODY), None);
                        kit::faint(ui, address.unwrap_or_default());
                        if let (Some(team), "To") = (&message.team, name) {
                            kit::faint(ui, format!("through @{team}"));
                        }
                    });
                });
            });
        }
        if message.hops >= MAX_HOPS {
            ui.horizontal_top(|ui| {
                kit::icon(ui, icons::WARNING, theme::ICON, Tone::Warn);
                kit::note(
                    ui,
                    format!(
                        "Agents have exchanged {} messages without you. Allow it only if they \
                         are still making progress.",
                        message.hops
                    ),
                );
            });
        }
        ui.add_space(4.0);
        kit::well(ui).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Inside another scrolling area, egui would offer it almost no height.
            let area = ScrollArea::vertical().max_height(300.0);
            area.min_scrolled_height(300.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let color = Palette::of(ui).text;
                let body = match text::clean(&message.text) {
                    body if body.trim().is_empty() => "(no text)".into(),
                    body => body,
                };
                ui.add(
                    Label::new(RichText::new(body).color(color))
                        .wrap()
                        .selectable(true),
                );
            });
        });
        for file in &message.attachments {
            ui.horizontal(|ui| {
                kit::icon(ui, icons::PAPERCLIP, theme::ICON, Tone::Plain);
                kit::text(
                    ui,
                    look::attachment(file),
                    theme::regular(theme::BODY),
                    None,
                );
                kit::faint(ui, text::one_line(&file.media_type, 60));
            });
        }
        waiting::context(ui, item);
        if theme::is_small(ui) {
            // Above, the names take the whole width.
            let time = item.timestamp.millis;
            kit::faint(ui, format!("Asked {}", text::when(time, now)))
                .on_hover_text(text::exact(time));
        }
        ui.add_space(4.0);
        if let Some(allowed) = app.model.outbox.answer(item.id) {
            let word = if allowed { "Allowed" } else { "Denied" };
            let machine = app.model.machine(message.machine);
            let line = match machine.filter(|machine| !machine.online) {
                Some(machine) => format!("{word}. Waiting for {} to be reachable", machine.name),
                None => format!("{word}. Waiting for the other machine to confirm"),
            };
            ui.horizontal_top(|ui| {
                kit::icon(ui, icons::CLOCK, theme::ICON, Tone::Plain);
                kit::note(ui, line);
            });
            return;
        }
        let waiting = is_answering(app, item).then_some("Your answer is on its way");
        let blocked = app.model.blocked().or(waiting);
        let hint = "Add a note (optional): why not, or what to do instead";
        Field::new(("note", item.id), hint).show(ui, note);
        kit::controls(ui, |ui| {
            let allow = Button::new("Allow")
                .icon(icons::CHECK)
                .primary()
                .blocked(blocked);
            if ui.add(allow).clicked() {
                answer = Some(true);
            }
            let deny = Button::new("Deny").icon(icons::X).danger().blocked(blocked);
            if ui.add(deny).clicked() {
                answer = Some(false);
            }
            if first {
                kit::faint(ui, "Press A to allow or D to deny");
            }
        });
    });
    answer
}
