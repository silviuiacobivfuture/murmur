//! What Claude Code itself asks: questions with choices, and whether it may use
//! a tool. The first answer counts, whether it is given here, on another screen
//! or in the terminal.

use std::time::Duration;

use eframe::egui::{Align, Label, Layout, Margin, RichText, Ui};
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

/// Those that were settled elsewhere a moment ago.
pub fn ended(app: &mut App, ui: &mut Ui) {
    let count = app.talk.cards.ended.len();
    let ended = std::mem::take(&mut app.talk.cards.ended).into_iter();
    let left: Vec<_> = ended
        .filter(|ended| ended.touched || ended.at.elapsed() < FAREWELL)
        .filter(|ended| {
            let id = ended.item.id;
            let stays = ui.push_id(id, |ui| kit::card(ui, |ui| farewell(app, ui, ended)));
            stays.inner
        })
        .collect();
    if left.len() < count {
        app.talk.cards.moved();
    }
    app.talk.cards.ended = left;
}

/// What a tool does, and what is shown of it.
fn tool(name: &str) -> (String, &'static str) {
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
pub fn title(app: &App, session: &str, item: &Item, dialog: &Dialog) -> String {
    let who = asker(app, session, item, dialog);
    match &dialog.ask {
        Ask::Permission(permission) => format!("{who} {}", tool(&permission.tool).0),
        Ask::Questions(questions) if questions.len() == 1 => format!("{who} asks you a question"),
        Ask::Questions(questions) => format!("{who} asks you {} questions", questions.len()),
    }
}

fn asker(app: &App, session: &str, item: &Item, dialog: &Dialog) -> String {
    app.title_in(session, &app.names_in(session).asker(item, &dialog.from))
}

fn origin(app: &App, session: &str, item: &Item, dialog: &Dialog) -> String {
    let from = app.names_in(session).asker(item, &dialog.from);
    let when = text::when(item.timestamp.millis, text::now());
    format!("{from} · {when}")
}

/// Why it cannot be answered now, if that is so.
fn busy(app: &App, session: &str, dialog: EntryId) -> Option<&'static str> {
    if cards::is_answered(app, session, dialog) {
        return Some("Your answer is on its way");
    }
    let sending = cards::is_sending(app, session, dialog).then_some("It is being sent");
    app.model.blocked().or(sending)
}

/// A dialog of any session. The answer goes there.
pub fn card(app: &mut App, ui: &mut Ui, session: &str, item: &Item) {
    if let Event::Dialog(dialog) = &item.event {
        ui.push_id(item.id, |ui| {
            kit::card(ui, |ui| contents(app, ui, session, item, dialog));
        });
    }
}

fn contents(app: &mut App, ui: &mut Ui, session: &str, item: &Item, dialog: &Dialog) {
    ui.spacing_mut().item_spacing.y = 12.0;
    let glyph = match dialog.ask {
        Ask::Permission(_) => icons::SHIELD_CHECK,
        Ask::Questions(_) => icons::BELL_RINGING,
    };
    let name = title(app, session, item, dialog);
    let from = origin(app, session, item, dialog);
    cards::title(ui, glyph, Palette::of(ui).warn, &name, &from);
    let busy = busy(app, session, item.id);
    let reply = match &dialog.ask {
        Ask::Permission(permission) => allow(app, ui, session, item, permission, busy),
        Ask::Questions(questions) => {
            let reply = choices::show(app, ui, session, item.id, questions, busy);
            let who = home::who_asks(app, session, item);
            home::its_work_below(app, ui, session, who);
            reply
        }
    };
    let Some(reply) = reply.filter(|_| cards::is_steady(app)) else {
        return;
    };
    let agent = asker(app, session, item, dialog);
    let request = Request::AnswerDialog {
        dialog: item.id,
        reply: reply.clone(),
    };
    let dialog = item.id;
    app.act_in(
        session,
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
fn allow(
    app: &mut App,
    ui: &mut Ui,
    session: &str,
    item: &Item,
    permission: &Permission,
    busy: Option<&str>,
) -> Option<DialogReply> {
    let p = Palette::of(ui);
    let Permission { detail, is_cut, .. } = permission;
    let (_, what) = tool(&permission.tool);
    let shown = text::clean(detail);
    let how_much = match is_cut {
        true => "Only the start of the",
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
    kit::well(ui)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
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
             you know the rest. To be safe, deny it and ask the agent for smaller steps."
        );
        cards::caution(ui, &warning);
    }
    let mut answer = None;
    let wanted = app.asked.takes_button(&(session.to_owned(), Some(item.id)));
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = cards::between(ui);
        // What is cut must not look like the obvious choice.
        let allow = match is_cut {
            true => Button::new("Allow anyway"),
            false => Button::new("Allow once").primary(),
        };
        let about = format!(
            "It happens now on {}, this one time. For the next one you are asked again.{}",
            item.machine,
            cards::needs_pin(app, session)
        );
        let allow = cards::pressing(ui, allow.icon(icons::CHECK).blocked(busy), &about);
        if allow.clicked() {
            answer = Some(DialogReply::Allow(true));
        }
        let deny = Button::new("Deny").icon(icons::X).danger().blocked(busy);
        let about = "It does not happen. The agent is told so and carries on without it.";
        let deny = cards::pressing(ui, deny, about);
        if deny.clicked() {
            answer = Some(DialogReply::Allow(false));
        }
        // A key goes to the button and no further. Enter then presses it.
        if let Some(wanted) = wanted.filter(|_| busy.is_none()) {
            if wanted { allow } else { deny }.request_focus();
        }
    });
    let end = "Without an answer it is denied 10 minutes after it was asked.";
    let who = home::who_asks(app, session, item);
    if theme::is_small(ui) || app.herdr.is_open {
        kit::details(ui, end);
        home::its_work_below(app, ui, session, who);
    } else {
        kit::small_controls(ui, |ui| {
            kit::right(ui, |ui| {
                home::its_work(app, ui, session, who);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    kit::faint(ui, end)
                });
            });
        });
    }
    answer
}

/// How it ended, from the history.
fn end(app: &App, id: EntryId) -> Option<Closed> {
    let mut newest = app.model.history.oldest_first().rev();
    newest.find_map(|item| match item.event {
        Event::DialogClosed { dialog, how } if dialog == id => Some(how),
        _ => None,
    })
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
    let how = match end(app, item.id) {
        Some(Closed::Terminal) => "It was answered in the terminal.",
        Some(Closed::Cancelled) => {
            "It needs no answer any more: the agent was stopped, or it went on without one."
        }
        Some(Closed::Expired) => "Nobody answered within 10 minutes, so it was denied.",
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
