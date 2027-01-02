//! Messages that wait for the Human's answer, as the Inbox shows them.

use eframe::egui::{Align, Color32, Label, Layout, RichText, Ui, text::LayoutJob};
use murmur_core::Address;
use murmur_proto::{Item, MAX_HOPS, Message};

use super::{
    home,
    message::bubble,
    signs,
    waiting::{self, is_answering, writer},
};
use crate::{
    app::App,
    icons, inbox,
    kit::{self, Button, Field},
    look,
    looks::{Who, Whose},
    people, text,
    theme::{self, Palette, Tone},
    threads,
    whose::Place,
};

/// Longer messages are cut until the Human wants to see all of them.
const LONG: usize = 7;
const CUT: usize = 6;
const LINE: usize = 45;
/// Between the parts of a line that names a sender or receiver.
const GAPS: f32 = 26.0;

pub fn card(app: &mut App, ui: &mut Ui, room: &str, item: &Item, first: bool) {
    let Some(message) = threads::message(item) else {
        return;
    };
    let key = (room.to_owned(), Some(item.id));
    let mut note = app.inbox.notes.remove(&key).unwrap_or_default();
    let answer = kit::block(ui, |ui| {
        request(app, ui, room, item, message, first, &mut note)
    });
    if !note.is_empty() {
        app.inbox.notes.insert(key, note);
    }
    // The card that was here before may have been meant.
    if let Some(allow) = answer.filter(|_| !app.inbox.is_settling()) {
        waiting::decide(app, room, item, message, allow);
    }
}

/// One of the two that a message is between.
struct Side {
    who: Who,
    title: String,
    place: Option<Place>,
}

/// Who asks, and for whom, must be readable in full before it is allowed.
fn party(ui: &mut Ui, name: &str, side: &Side, about: &str) {
    let (title, place) = (&side.title, side.place.as_ref());
    kit::labelled(ui, name, |ui| {
        kit::who_icon(ui, side.who.whose, theme::ICON);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let color = side.who.whose.color(&Palette::of(ui));
            let title = RichText::new(title).font(kit::strong(ui)).color(color);
            ui.add(Label::new(title).wrap());
            if let Some(place) = place {
                kit::place_mark(ui, place);
            }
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

pub fn said(app: &mut App, ui: &mut Ui, key: &inbox::Key, message: &Message) {
    let long = is_long(&message.text);
    let cut = long && !app.home.whole.contains(key);
    kit::well(ui, |ui| words(ui, message, cut));
    fold(app, ui, key, (long, cut));
}

/// The same on the ground of whoever wrote it.
pub fn said_by(app: &mut App, ui: &mut Ui, key: &inbox::Key, message: &Message, whose: Whose) {
    let long = is_long(&message.text);
    let cut = long && !app.home.whole.contains(key);
    let shown = (whose, false);
    bubble(ui, &message.text, 48.0, shown, |ui| {
        words(ui, message, cut);
    });
    fold(app, ui, key, (long, cut));
}

fn words(ui: &mut Ui, message: &Message, cut: bool) {
    let body = match text::clean(&message.text) {
        body if body.trim().is_empty() => "(no text)".into(),
        body => body,
    };
    let color = Palette::of(ui).text;
    let mut body = LayoutJob::simple(body, theme::regular(theme::BODY), color, f32::INFINITY);
    for section in &mut body.sections {
        section.format.line_height = Some(theme::LINE);
    }
    if cut {
        body.wrap.max_rows = CUT;
    }
    ui.add(Label::new(body).wrap().selectable(true));
}

/// Shows all of a long message, or less of it again.
fn fold(app: &mut App, ui: &mut Ui, key: &inbox::Key, (long, cut): (bool, bool)) {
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
    room: &str,
    item: &Item,
    message: &Message,
    first: bool,
    note: &mut String,
) -> Option<bool> {
    let mut answer = None;
    let now = text::now();
    let to = app.names_in(room).receiver(message);
    ui.push_id(item.id, |ui| {
        let from = app.names_in(room).author(item, message);
        // The machine is there even if it is the only one, since the answer
        // depends on it.
        let place = |who: &Address| Place {
            agent: Some(who.agent.to_string()),
            machine: who.machine.to_string(),
            is_this: app
                .model
                .agent(who)
                .is_some_and(|(machine, _)| machine.is_this),
        };
        let through = message.group.as_ref();
        let through = through.map_or_else(String::new, |group| format!("through @{group}"));
        let time = item.timestamp.millis;
        let when = text::when(time, now);
        let person = people::author(item);
        let asks = match &from {
            Some(author) => Side {
                who: app.look_in(room, author, person.clone()),
                title: format!(
                    "{}{}",
                    app.title_in(room, author),
                    people::of(person.as_deref())
                ),
                place: Some(place(author)),
            },
            None => Side {
                who: app.model.look_of_writer(item, None),
                title: writer(app, room, item, message),
                place: None,
            },
        };
        let gets = Side {
            who: app.look_in(room, &to, None),
            title: app.title_in(room, &to),
            place: Some(place(&to)),
        };
        let parties = [
            ("From", asks, String::new(), when.as_str()),
            ("To", gets, through, ""),
        ];
        let fits = |(_, side, about, when): &(&str, Side, String, &str)| {
            let width = |text: &str, font| {
                let text = text.to_owned();
                let galley = ui.painter().layout_no_wrap(text, font, Color32::WHITE);
                galley.size().x
            };
            let place = side.place.as_ref().map_or(0.0, |place| {
                width(&place.words(), theme::medium(theme::SMALL)) + theme::ICON_SMALL + GAPS
            });
            let about = place
                + width(about, theme::regular(theme::SMALL))
                + width(when, theme::regular(theme::SMALL));
            theme::LABEL + theme::ICON + width(&side.title, theme::bold(theme::BODY)) + about + GAPS
                <= ui.available_width() - signs::SIDE - theme::GAP
        };
        let stacked = !parties.iter().all(fits);
        ui.horizontal_top(|ui| {
            signs::Sign::Message.show(ui);
            ui.vertical(|ui| {
                for (name, side, about, when) in parties {
                    if stacked {
                        party(ui, name, &side, &about);
                        continue;
                    }
                    ui.horizontal(|ui| {
                        ui.set_height(22.0);
                        kit::label(ui, name);
                        kit::right(ui, |ui| {
                            if !when.is_empty() {
                                kit::faint(ui, when).on_hover_text(text::exact(time));
                            }
                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                let whose = side.who.whose;
                                kit::who_icon(ui, whose, theme::ICON);
                                let color = whose.color(&Palette::of(ui));
                                kit::text_in(ui, side.title, kit::strong(ui), color);
                                if let Some(place) = &side.place {
                                    kit::place_mark(ui, place);
                                }
                                kit::faint(ui, about);
                            });
                        });
                    });
                }
            });
        });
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
        said(app, ui, &(room.to_owned(), Some(item.id)), message);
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
        if let Some(allowed) = waiting::given(app, room, item) {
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
        let waiting = is_answering(app, room, item).then_some("Your answer is on its way");
        let blocked = app.model.blocked().or(waiting);
        let hint = "Add a note (optional): why not, or what to do instead";
        let field = Field::new(("note", room, item.id), hint).show(ui, note);
        if app.asked.takes_field(&(room.to_owned(), Some(item.id))) {
            field.request_focus();
        }
        let small = theme::is_small(ui);
        let who = home::who_asks(app, room, item);
        kit::controls(ui, |ui| {
            answer = waiting::buttons(ui, blocked);
            if first && !small && app.prefs.has_letters() {
                key_hint(ui);
            }
            kit::right(ui, |ui| home::its_work(app, ui, room, who));
        });
        super::why::show(app, ui, room, item);
    });
    answer
}

fn key_hint(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.x = 5.0;
    for (key, does) in [
        ("J", "marks it, then"),
        ("A", "allows and"),
        ("D", "denies"),
    ] {
        kit::keys(ui, key);
        kit::faint(ui, does);
    }
}
