//! Agents that people ask each other for: the card in the Inbox, and the list on the page
//! of the room. Both sides see the same, and both can end it.

use eframe::egui::{Label, RichText, Ui};
use murmur_core::Address;
use murmur_proto::{PeopleAsk, Request, WishInfo, WishState};

use super::cards;
use crate::{
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, ask_first::AskFirst, wish::WishSheet},
    persons::wishes::Wishing,
    share::words,
    text,
    theme::{self, Palette, Tone},
};

/// The list shows no more at first.
const FIRST: usize = 5;

fn wanted(wish: &WishInfo) -> String {
    let now = text::now();
    match wish.millis {
        Some(millis) => format!("Wanted for {}", text::span(now, now + millis)),
        None => "Wanted until one of you ends it".into(),
    }
}

pub fn card(app: &mut App, ui: &mut Ui, room: &str, wish: &WishInfo) {
    let who = words::person(wish.person.as_ref());
    kit::block(ui, |ui| {
        let title = format!("{who} asks you for an agent");
        let about = format!("{who} is a person · {}", text::when(wish.at, text::now()));
        let color = Palette::of(ui).guest;
        cards::title(ui, icons::USER_CHECK, color, &title, &about);
        let why = match wish.why.is_empty() {
            true => "The reason is hidden here. Log in to read it.".into(),
            false => text::clean(&wish.why),
        };
        ui.add(Label::new(RichText::new(why)).wrap().selectable(true));
        let words = format!(
            "{}. You choose the agent and what {who} can do with it.",
            wanted(wish)
        );
        kit::note(ui, words);
        answers(app, ui, room, wish);
    });
}

/// The yes and the no. The agents of a room are known only while it is shown.
fn answers(app: &mut App, ui: &mut Ui, room: &str, wish: &WishInfo) {
    let blocked = app.cannot_go(room).or(app.model.blocked());
    let (mut yes, mut no) = (false, false);
    kit::controls(ui, |ui| {
        let choose = Button::new("Choose an agent").icon(icons::ROBOT).primary();
        yes = ui.add(choose.blocked(blocked)).clicked();
        let refuse = Button::new("Say no").icon(icons::X).danger();
        no = ui.add(refuse.blocked(blocked)).clicked();
    });
    if !(yes || no) {
        return;
    }
    if !app.is_here(room) {
        app.switch(ui.ctx(), room);
    }
    app.overlay = Some(match yes {
        true => WishSheet::lend(wish, room),
        false => WishSheet::refuse(wish, room),
    });
}

fn state(state: WishState) -> (&'static str, &'static str, Tone) {
    match state {
        WishState::Waits => (icons::HOURGLASS, "Waits for an answer", Tone::Plain),
        WishState::Expired => (icons::CLOCK, "Nobody answered in 7 days", Tone::Plain),
        WishState::Refused => (icons::X, "Refused", Tone::Bad),
        WishState::Lent => (icons::CHECK_CIRCLE, "Lent", Tone::Good),
        WishState::Over => (icons::CLOCK, "The time is over", Tone::Plain),
        WishState::Ended => (icons::LOCK, "Ended", Tone::Plain),
    }
}

pub fn list(app: &mut App, ui: &mut Ui) {
    app.want_wishes();
    let here = app.here();
    let (all, failure) = app.persons.wishes.of(&here);
    let (all, failure) = (all.to_vec(), failure.map(|one| text::clean(&one.message)));
    if all.is_empty() && failure.is_none() {
        return;
    }
    ui.add_space(4.0);
    kit::heading(ui, "Agents that you lend each other");
    if let Some(failure) = failure {
        let words = format!("The newest may be missing: {failure}");
        kit::sign(ui, icons::WARNING_CIRCLE, &words, Tone::Bad);
    }
    let id = ui.scope_id().with(("all wishes", &here));
    let shows_all = ui
        .data(|data| data.get_temp::<bool>(id))
        .unwrap_or_default();
    let count = if shows_all { all.len() } else { FIRST };
    kit::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 12.0;
        for wish in all.iter().take(count) {
            ui.push_id(("wish", wish.id), |ui| line(app, ui, &here, wish));
        }
    });
    if all.len() > count {
        let more = format!("Show {} more", all.len() - count);
        if ui.add(Button::new(&more)).clicked() {
            ui.data_mut(|data| data.insert_temp(id, true));
        }
    }
}

fn line(app: &mut App, ui: &mut Ui, here: &str, wish: &WishInfo) {
    let who = words::person(wish.person.as_ref());
    let (glyph, word, tone) = state(wish.state);
    ui.horizontal_top(|ui| {
        kit::icon(ui, glyph, theme::ICON_LIST, tone);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let title = match wish.is_yours {
                true => format!("You asked {who} for an agent"),
                false => format!("{who} asked you for an agent"),
            };
            kit::text(ui, title, theme::medium(theme::BODY), None);
            kit::small(ui, format!("For: {}", text::clean(&wish.why)));
            if let (Some(agent), Some(level)) = (&wish.agent, wish.level) {
                let end = match wish.until {
                    Some(until) => format!("until {}", words::end(until)),
                    None => "until one of you ends it".into(),
                };
                kit::small(ui, format!("{agent} · {} · {end}", level.name()));
            }
            if !wish.answer.is_empty() {
                kit::small(ui, format!("Answer: {}", text::clean(&wish.answer)));
            }
            let word = match (wish.state, wish.ended_by_you) {
                (WishState::Ended, true) => "You ended it".into(),
                (WishState::Ended, false) => format!("{who} ended it"),
                _ => word.to_owned(),
            };
            let time = text::when(wish.since, text::now());
            kit::faint(ui, format!("{word} · {time}"));
            acts(app, ui, here, wish, &who);
        });
    });
}

fn acts(app: &mut App, ui: &mut Ui, here: &str, wish: &WishInfo, who: &str) {
    let blocked = app.model.blocked();
    let (label, done) = match (wish.state, wish.is_yours) {
        (WishState::Waits, false) => return answers(app, ui, here, wish),
        (WishState::Waits, true) => ("Take back", "You took your request back".into()),
        (WishState::Lent, true) => ("End", format!("You do not use the agent of {who} any more")),
        (WishState::Lent, false) => ("End", format!("{who} cannot use your agent any more")),
        _ => return,
    };
    let borrowed = app.shares.all_borrowed().into_iter();
    let lent = wish
        .agent
        .clone()
        .filter(|_| wish.is_yours && label == "End");
    let lent = lent.and_then(|agent| {
        let mut all = borrowed.filter(|one| one.room == here && one.human == wish.person);
        Some((all.next()?.key.clone(), agent))
    });
    kit::small_controls(ui, |ui| {
        if let Some((key, agent)) = lent {
            let named = format!("Open {agent}");
            let open = Button::new("Open").named(&named).small();
            if ui.add(open).clicked() {
                app.open_shared(&key, Some(agent));
            }
        }
        if ui
            .add(Button::new(label).small().blocked(blocked))
            .clicked()
        {
            match (&wish.agent, wish.state) {
                (Some(agent), WishState::Lent) => ask_end(app, wish, who, agent, done),
                _ => app.end_wish(wish.id, done),
            }
        }
    });
}

/// The same question as for the access of a person, see `shared::ask_end`.
fn ask_end(app: &mut App, wish: &WishInfo, who: &str, agent: &Address, done: String) {
    let (title, first) = match wish.is_yours {
        true => (
            format!("End your use of {agent}?"),
            format!("You cannot write to {agent} any more"),
        ),
        false => (
            format!("End the access of {who} to {agent}?"),
            format!("{who} cannot write to {agent} any more"),
        ),
    };
    let lines = vec![
        first,
        "What was read or sent cannot be taken back".into(),
        "Work that an agent began goes on. To stop it, stop the agent".into(),
        "To have it again, ask for it again".into(),
    ];
    let request = Request::People(PeopleAsk::End { wish: wish.id });
    app.overlay = Some(Overlay::AskFirst(Box::new(AskFirst {
        effects: Some(("It counts at once:".into(), lines)),
        ..AskFirst::new(title, "End access now", Wishing::End(done).into(), request)
    })));
}
