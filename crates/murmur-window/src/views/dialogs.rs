//! What Claude Code itself asks: questions with choices, and whether it may use
//! a tool. The first answer counts, whether it is given here, on another screen
//! or in the terminal.

use std::time::Duration;

use eframe::egui::{CornerRadius, Frame, Label, Margin, RichText, Ui};
use murmur_proto::{Ask, Closed, Dialog, DialogReply, EntryId, Event, Item, Permission, Request};

use super::{
    cards::{self, Ended},
    choices, home,
};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    text,
    theme::{self, Palette, Tone},
};

/// How long one that ended elsewhere is still shown if nothing was written in it.
const FAREWELL: Duration = Duration::from_secs(60);
/// From here on the number of lines is worth telling.
const MANY_LINES: usize = 12;

/// Those that were settled elsewhere while the Human was at them. The Inbox has the others
/// in the list of what was answered, and the panes of herdr show them for a moment.
pub fn ended(app: &mut App, ui: &mut Ui) {
    let count = app.talk.cards.ended.len();
    let ended = std::mem::take(&mut app.talk.cards.ended).into_iter();
    let left: Vec<_> = ended
        .filter(|ended| {
            let is_new = app.herdr.is_open && ended.at.elapsed() < FAREWELL;
            ended.touched || is_new
        })
        .filter(|ended| {
            let id = ended.item.id;
            let stays = ui.push_id(id, |ui| kit::block(ui, |ui| farewell(app, ui, ended)));
            stays.inner
        })
        .collect();
    if left.len() < count {
        app.talk.cards.moved();
    }
    app.talk.cards.ended = left;
}

/// What a tool does, and what is shown of it.
pub fn tool(name: &str) -> (String, &'static str) {
    let (does, what) = match name {
        "Bash" => ("wants to run a command", "command"),
        "Write" => ("wants to write a file", "file"),
        "Edit" => ("wants to change a file", "change"),
        "WebFetch" => ("wants to open a web page", "request"),
        "WebSearch" => ("wants to search the web", "request"),
        other => {
            let name = text::one_line(other, 80);
            return (format!("wants to use {name}"), "request");
        }
    };
    (does.into(), what)
}

/// Who asks for what.
pub fn title(app: &App, room: &str, item: &Item, dialog: &Dialog) -> String {
    let who = asker(app, room, item, dialog);
    match &dialog.ask {
        Ask::Permission(permission) => format!("{who} {}", tool(&permission.tool).0),
        Ask::Questions(questions) if questions.len() == 1 => format!("{who} asks you a question"),
        Ask::Questions(questions) => format!("{who} asks you {} questions", questions.len()),
    }
}

fn asker(app: &App, room: &str, item: &Item, dialog: &Dialog) -> String {
    app.words_in(room, &app.names_in(room).asker(item, &dialog.from))
}

fn origin(app: &App, room: &str, item: &Item, dialog: &Dialog) -> String {
    let from = app.names_in(room).asker(item, &dialog.from);
    let (since, now) = (item.timestamp.millis, text::now());
    match &dialog.ask {
        Ask::Questions(_) => format!("{from} · stands still for {}", text::span(since, now)),
        Ask::Permission(_) => format!("{from} · {}", text::when(since, now)),
    }
}

/// Why it cannot be answered now, if that is so.
pub fn busy(app: &App, room: &str, dialog: EntryId) -> Option<&'static str> {
    if cards::is_answered(app, room, dialog) {
        return Some("Your answer is on its way");
    }
    let sending = cards::is_sending(app, room, dialog).then_some("It is being sent");
    app.model.blocked().or(sending)
}

/// A dialog of any room. The answer goes there.
pub fn card(app: &mut App, ui: &mut Ui, room: &str, item: &Item) {
    if let Event::Dialog(dialog) = &item.event {
        ui.push_id(item.id, |ui| match &dialog.ask {
            Ask::Questions(_) if !app.herdr.is_open => {
                of_claude(ui, |ui| contents(app, ui, room, item, dialog));
            }
            _ => kit::block(ui, |ui| contents(app, ui, room, item, dialog)),
        });
    }
}

/// Claude itself asks here, which nothing else looks like.
pub fn of_claude(ui: &mut Ui, contents: impl FnOnce(&mut Ui)) {
    /// How much of the colour of agents its surface has.
    const SHARE: f32 = 0.09;
    let p = Palette::of(ui);
    Frame::new()
        .fill(p.page.lerp_to_gamma(p.agent, SHARE))
        .corner_radius(CornerRadius::same(theme::ROUND))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui);
        });
}

fn contents(app: &mut App, ui: &mut Ui, room: &str, item: &Item, dialog: &Dialog) {
    ui.spacing_mut().item_spacing.y = 12.0;
    let p = Palette::of(ui);
    let (glyph, color) = match dialog.ask {
        Ask::Permission(_) => (icons::SHIELD_CHECK, p.warn),
        Ask::Questions(_) => (icons::ROBOT, p.agent),
    };
    let name = title(app, room, item, dialog);
    let from = origin(app, room, item, dialog);
    cards::title(ui, glyph, color, &name, &from);
    let busy = busy(app, room, item.id);
    let reply = match &dialog.ask {
        Ask::Permission(permission) => allow(app, ui, room, item, permission, busy),
        Ask::Questions(questions) => {
            let reply = choices::show(app, ui, room, item.id, questions, busy);
            let who = home::who_asks(app, room, item);
            home::its_work_below(app, ui, room, who);
            reply
        }
    };
    if let Some(reply) = reply {
        send(app, room, item, dialog, reply);
    }
}

/// Sends an answer, unless a card has just moved.
pub fn send(app: &mut App, room: &str, item: &Item, dialog: &Dialog, reply: DialogReply) {
    if !cards::is_steady(app) {
        return;
    }
    let agent = asker(app, room, item, dialog);
    let request = Request::AnswerDialog {
        dialog: item.id,
        reply: reply.clone(),
    };
    let dialog = item.id;
    app.act_in(
        room,
        Action::Dialog {
            dialog,
            agent,
            reply,
        },
        request,
    );
}

/// All that is known of what would happen, never in a part that scrolls, so
/// that nothing of it can be missed.
pub fn allow(
    app: &mut App,
    ui: &mut Ui,
    room: &str,
    item: &Item,
    permission: &Permission,
    busy: Option<&str>,
) -> Option<DialogReply> {
    let p = Palette::of(ui);
    let Permission { detail, is_cut, .. } = permission;
    let (_, what) = tool(&permission.tool);
    let shown = text::clean(detail);
    let how_much = match is_cut {
        true => "Only a part of the",
        false => "The whole",
    };
    let lines = match shown.split('\n').count() {
        count if count > MANY_LINES => format!(", {count} lines"),
        _ => String::new(),
    };
    let intro = RichText::new(format!("{how_much} {what}{lines}:"));
    let intro = intro.font(theme::regular(theme::SMALL)).color(p.soft);
    ui.add(Label::new(intro).wrap());
    let is_hidden = shown != detail.replace("\r\n", "\n");
    kit::well(ui, |ui| {
        let body = match shown.trim().is_empty() {
            true => "(nothing to show)".into(),
            false => shown.strip_suffix('\n').unwrap_or(&shown).to_owned(),
        };
        let body = RichText::new(body)
            .monospace()
            .line_height(Some(theme::MONO_LINE))
            .color(p.text);
        ui.add(Label::new(body).wrap().selectable(true));
    });
    if is_hidden {
        let warning = format!(
            "This {what} has invisible characters, which are left out here. That can be a \
             trick. If you do not know why, deny it."
        );
        cards::caution(ui, &warning);
    }
    if *is_cut {
        let warning = format!(
            "You do not see everything: the {what} is too long to show here. Allow it only if \
             you know the rest. To be safe, deny it. Then ask the agent for smaller steps."
        );
        cards::caution(ui, &warning);
    }
    let mut answer = None;
    let wanted = app.asked.takes_button(&(room.to_owned(), Some(item.id)));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = cards::between(ui);
        // What is cut must not look like the obvious choice.
        let allow = match is_cut {
            true => Button::new("Allow anyway"),
            false => Button::new("Allow once").primary(),
        };
        let about = format!(
            "It happens now on {}, this one time. murmur asks you again for the next one.{}",
            item.machine,
            cards::needs_pin(app, room)
        );
        let allow = cards::pressing(ui, allow.icon(icons::CHECK).blocked(busy), &about);
        if allow.clicked() {
            answer = Some(DialogReply::Allow(true));
        }
        let deny = Button::new("Deny").icon(icons::X).danger().blocked(busy);
        let about = "It does not happen. murmur tells the agent, and it goes on without it.";
        let deny = cards::pressing(ui, deny, about);
        if deny.clicked() {
            answer = Some(DialogReply::Allow(false));
        }
        // A key goes to the button and no further. Enter then presses it.
        if let Some(wanted) = wanted.filter(|_| busy.is_none()) {
            if wanted { allow } else { deny }.request_focus();
        }
    });
    let end = ends(item);
    let who = home::who_asks(app, room, item);
    kit::details(ui, &end);
    home::its_work_below(app, ui, room, who);
    answer
}

/// What happens without an answer, and when.
fn ends(item: &Item) -> String {
    const MINUTE: u64 = 60_000;
    let end = item.timestamp.millis.saturating_add(10 * MINUTE);
    let left = match end.saturating_sub(text::now()).div_ceil(MINUTE) {
        0 => "It is about to end.".into(),
        minutes => format!("About {minutes} min are left."),
    };
    format!("If nobody answers within 10 minutes, murmur denies it. {left}")
}

/// Returns whether it stays.
fn farewell(app: &App, ui: &mut Ui, ended: &Ended) -> bool {
    let item = &ended.item;
    let Event::Dialog(dialog) = &item.event else {
        return false;
    };
    ui.spacing_mut().item_spacing.y = 12.0;
    let name = format!("Settled: {}", title(app, &app.here(), item, dialog));
    let color = Palette::of(ui).tone(Tone::Plain);
    let from = origin(app, &app.here(), item, dialog);
    cards::title(ui, icons::CHECK_CIRCLE, color, &name, &from);
    let how = match app.closed(item.id) {
        Some(Closed::Terminal) => "It was answered in the terminal.",
        Some(Closed::Cancelled) => {
            "It needs no answer any more: the agent was stopped, or it went on without one."
        }
        Some(Closed::Expired) => "Nobody answered within 10 minutes, so murmur denied it.",
        Some(Closed::Murmur(_)) => "It was answered on another screen.",
        None => "It was answered elsewhere, or is not needed any more.",
    };
    let lost = match ended.touched {
        true => " What you chose here was not sent.",
        false => "",
    };
    kit::note(ui, format!("{how}{lost}"));
    !kit::controls(ui, |ui| ui.add(Button::new("OK")).clicked())
}
