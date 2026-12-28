//! Messages that wait for the Human's answer, as Home shows them.

use eframe::egui::{Align, Color32, Key, Label, Layout, RichText, Ui, text::LayoutJob};
use murmur_proto::{InboxItem, Item, MAX_HOPS, Message, Waiting};

use super::waiting::{self, is_answering, writer};
use crate::{
    app::App,
    icons, inbox,
    kit::{self, Button, Field},
    look, text,
    theme::{self, Palette, Tone},
    threads,
};

/// Longer messages are cut until the Human wants to see all of them.
const LONG: usize = 7;
const CUT: usize = 6;
const LINE: usize = 45;
/// Between the parts of a line that names a sender or receiver.
const GAPS: f32 = 26.0;

/// The first message that waits for an answer, in any session.
pub fn next(app: &App) -> Option<InboxItem> {
    let open = app.inbox.open();
    let mut open = open.iter().filter(|entry| match &entry.what {
        Waiting::Approval { item } => !is_answering(app, &entry.session, item),
        _ => false,
    });
    open.next().cloned()
}

/// A allows the first message and D denies it.
pub fn keys(app: &mut App, ui: &Ui) {
    if app.typing || app.overlay.is_some() || !app.model.is_online() {
        return;
    }
    let pressed = |key| ui.input(|i| i.modifiers.is_none() && i.key_pressed(key));
    let allow = match (pressed(Key::A), pressed(Key::D)) {
        (true, _) => true,
        (_, true) => false,
        _ => return,
    };
    if let Some(entry) = next(app)
        && let Waiting::Approval { item } = &entry.what
        && let Some(message) = threads::message(item)
    {
        waiting::decide(app, &entry.session, item, message, allow);
    }
}

pub fn card(app: &mut App, ui: &mut Ui, session: &str, item: &Item, first: bool) {
    let Some(message) = threads::message(item) else {
        return;
    };
    let key = (session.to_owned(), Some(item.id));
    let mut note = app.inbox.notes.remove(&key).unwrap_or_default();
    let answer = kit::card(ui, |ui| {
        request(app, ui, session, item, message, first, &mut note)
    });
    if !note.is_empty() {
        app.inbox.notes.insert(key, note);
    }
    // The card that was here before may have been meant.
    if let Some(allow) = answer.filter(|_| !app.inbox.is_settling()) {
        waiting::decide(app, session, item, message, allow);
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

fn is_long(text: &str) -> bool {
    let lines = text.split('\n').take(LONG + 1);
    let lines = lines.map(|line| {
        line.chars()
            .take(LINE * LONG + 1)
            .count()
            .div_ceil(LINE)
            .max(1)
    });
    lines.sum::<usize>() > LONG
}

fn said(app: &mut App, ui: &mut Ui, key: &inbox::Key, message: &Message) {
    let long = is_long(&message.text);
    let cut = long && !app.home.whole.contains(key);
    kit::well(ui).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let body = match text::clean(&message.text) {
            body if body.trim().is_empty() => "(no text)".into(),
            body => body,
        };
        let color = Palette::of(ui).text;
        let mut body = LayoutJob::simple(body, theme::regular(theme::BODY), color, f32::INFINITY);
        if cut {
            body.wrap.max_rows = CUT;
        }
        ui.add(Label::new(body).wrap().selectable(true));
    });
    if long {
        let label = match cut {
            true => "Show the whole message",
            false => "Show less",
        };
        if ui.add(Button::new(label).small()).clicked() {
            match cut {
                true => app.home.whole.insert(key.clone()),
                false => app.home.whole.remove(key),
            };
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn request(
    app: &mut App,
    ui: &mut Ui,
    session: &str,
    item: &Item,
    message: &Message,
    first: bool,
    note: &mut String,
) -> Option<bool> {
    let mut answer = None;
    let now = text::now();
    let to = app.names_in(session).receiver(message);
    ui.push_id(item.id, |ui| {
        let from = app.names_in(session).author(item, message);
        let from = from.map_or_else(String::new, |author| author.to_string());
        let mut receiver = to.to_string();
        if let Some(team) = &message.team {
            receiver += &format!("  through @{team}");
        }
        let time = item.timestamp.millis;
        let when = text::when(time, now);
        let parties = [
            (
                "From",
                writer(app, session, item, message),
                from,
                when.as_str(),
            ),
            ("To", app.title_in(session, &to), receiver, ""),
        ];
        let fits = |(_, title, address, when): &(&str, String, String, &str)| {
            let width = |text: &str, font| {
                let text = text.to_owned();
                let galley = ui.painter().layout_no_wrap(text, font, Color32::WHITE);
                galley.size().x
            };
            let about = width(address, theme::regular(theme::BODY))
                + width(when, theme::regular(theme::BODY));
            theme::LABEL + width(title, theme::bold(theme::BODY)) + about + GAPS
                <= ui.available_width()
        };
        let stacked = theme::is_small(ui) && !parties.iter().all(fits);
        for (name, title, address, when) in parties {
            if stacked {
                party(ui, name, title, &address.replace("  ", " "));
                continue;
            }
            ui.horizontal(|ui| {
                ui.set_height(20.0);
                kit::label(ui, name);
                kit::right(ui, |ui| {
                    if !when.is_empty() {
                        kit::faint(ui, when).on_hover_text(text::exact(time));
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        kit::text(ui, title, theme::bold(theme::BODY), None);
                        kit::faint(ui, address);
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
        said(app, ui, &(session.to_owned(), Some(item.id)), message);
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
        if stacked {
            // Above, the names take the whole width.
            kit::faint(ui, format!("Asked {when}")).on_hover_text(text::exact(time));
        }
        ui.add_space(4.0);
        if let Some(allowed) = waiting::given(app, session, item) {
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
        let waiting = is_answering(app, session, item).then_some("Your answer is on its way");
        let blocked = app.model.blocked().or(waiting);
        let hint = "Add a note (optional): why not, or what to do instead";
        Field::new(("note", session, item.id), hint).show(ui, note);
        kit::controls(ui, |ui| {
            answer = waiting::buttons(ui, blocked);
            if first && !theme::is_small(ui) {
                kit::faint(ui, "Press A to allow or D to deny");
            }
        });
    });
    answer
}
