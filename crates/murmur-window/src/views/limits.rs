//! How much agents may do without the Human: what is set for an agent, the room and all
//! rooms, and who waits at a limit. The page has the same in `limits/limits.js`.

pub mod rules;
pub mod used;

use eframe::egui::{Label, RichText, Ui};
use murmur_core::Address;
use murmur_proto::{
    AtLimit, InboxItem, LimitAsk, LimitKind, LimitNotice, LimitOf, MachineInfo, Request, Status,
    Waiting, WorkLimits,
};

use super::{cards, fields::setting};
use crate::{
    action::Action,
    app::App,
    icons,
    kit::{self, Button},
    overlays::{Overlay, bounds::Bounds, pin},
    text,
    theme::{Palette, Tone},
};

pub const NOTE: &str = "At a limit nothing is ended. The agent stops after its turn, and its \
     messages wait. What you write always arrives. Only you can set limits, never an agent.";
const ORDER: &str = "For one agent, open its page. Its own limit counts before that of the room, \
     and that of the room before that of all rooms.";

/// What is set at one place of the shown room.
pub fn at(app: &App, of: &LimitOf<Address>) -> WorkLimits {
    let rows = app.model.settings().map_or(&[][..], |now| &now.limits);
    let row = rows.iter().find(|row| row.of == *of);
    row.map_or_else(WorkLimits::default, |row| row.limits)
}

/// The place whose limit stopped the agent: the nearest one that says something.
fn place_of(app: &App, agent: &Address, kind: LimitKind) -> LimitOf<Address> {
    let places = [LimitOf::Agent(agent.clone()), LimitOf::Room, LimitOf::All];
    let mut places = places.into_iter();
    places
        .find(|of| at(app, of).get(kind).is_some())
        .unwrap_or(LimitOf::Room)
}

/// Sends something of the Human about limits and rules, to any room.
pub(super) fn send(app: &mut App, room: &str, ask: LimitAsk, done: String, failed: String) {
    let action = Action::Limiting {
        ask: ask.clone(),
        done,
        failed,
    };
    app.act_in(room, action, Request::Limits(ask));
}

/// What belongs to a room is opened there.
pub(super) fn go(app: &mut App, ui: &Ui, room: &str) {
    if !app.is_here(room) {
        app.switch(ui.ctx(), room);
    }
}

pub fn open(app: &mut App, of: LimitOf<Address>) {
    let sheet = Bounds::new(at(app, &of), of);
    pin::before(app, Overlay::Bounds(Box::new(sheet)));
}

/// In the Inbox.
pub fn card(app: &mut App, ui: &mut Ui, room: &str, entry: &InboxItem) {
    match &entry.what {
        Waiting::Limit { notice } => stopped(app, ui, room, notice),
        Waiting::Rule { notice } => rules::card(app, ui, room, notice),
        _ => {}
    }
}

pub fn title(app: &App, room: &str, entry: &InboxItem) -> String {
    match &entry.what {
        Waiting::Limit { notice } => {
            let who = app.words_in(room, &notice.agent);
            format!("{who} waits at a limit")
        }
        Waiting::Rule { notice } => rules::title(notice).into(),
        _ => String::new(),
    }
}

/// An agent that stopped, with both ways to let it go on.
pub fn stopped(app: &mut App, ui: &mut Ui, room: &str, notice: &LimitNotice) {
    let LimitNotice {
        agent,
        reached,
        leads,
    } = notice;
    let limit = reached.limit;
    let sending = app.is_pending_in(room, |action| {
        matches!(action, Action::Limiting { ask: LimitAsk::GoOn { agent: of, .. }, .. } if of == agent)
    });
    let sending = sending.then_some("It is being sent");
    let blocked = app.model.blocked().or(app.cannot_go(room)).or(sending);
    let who = app.words_in(room, agent);
    let (mut once, mut change) = (false, false);
    kit::block(ui, |ui| {
        let about = format!("{agent} · since {}", text::exact(reached.since));
        let color = Palette::of(ui).tone(Tone::Warn);
        cards::title(ui, icons::HAND_PALM, color, &reached.what(&who), &about);
        ui.add(Label::new(RichText::new(reached.next())).wrap());
        for line in notes(reached, *leads) {
            kit::note(ui, line);
        }
        kit::controls(ui, |ui| {
            let button = Button::new("Go on once").icon(icons::CHECK).primary();
            let button = button.tip(reached.once()).blocked(blocked);
            once = ui.add(button).clicked();
            let button = Button::new("Change the limit").icon(icons::PENCIL_SIMPLE);
            change = ui.add(button.blocked(blocked)).clicked();
        });
        kit::note(ui, format!("Go on once: {}", reached.once()));
    });
    if once {
        let ask = LimitAsk::GoOn {
            agent: agent.clone(),
            limit,
        };
        let (done, failed) = (format!("{who} goes on"), format!("{who} still waits"));
        send(app, room, ask, done, failed);
    }
    if change {
        // Only the shown room says what is set.
        let is_here = app.is_here(room);
        go(app, ui, room);
        if is_here {
            open(app, place_of(app, agent, limit));
        } else {
            app.notices
                .done("This is in another room. Open it again here".into(), None);
        }
    }
}

fn notes(reached: &AtLimit, leads: bool) -> Vec<String> {
    let mut notes = Vec::new();
    if leads {
        notes.push("It is the lead, so the other agents may wait for it too.".into());
    }
    if reached.waits > 0 {
        let waits = text::plural(reached.waits.into(), "message waits", "messages wait");
        notes.push(format!("{waits} for it."));
    }
    if let Some(until) = reached.until {
        let until = text::exact(until);
        notes.push(format!("Claude begins a new window {until}."));
    }
    notes
}

fn waiting(status: &Status) -> Vec<LimitNotice> {
    let of_machine = |machine: &MachineInfo| {
        let facts = machine.facts.iter().flat_map(|facts| &facts.limits);
        let found = facts.filter_map(|(agent, facts)| {
            Some(LimitNotice {
                agent: Address {
                    agent: agent.clone(),
                    machine: machine.name.clone(),
                },
                reached: facts.reached.clone()?,
                leads: false,
            })
        });
        found.collect::<Vec<_>>()
    };
    status.machines.iter().flat_map(of_machine).collect()
}

/// For the page of the room while this part is closed.
pub fn in_short(status: &Status) -> String {
    let set = match status.settings.limits.is_empty() {
        true => "No limit",
        false => "Some limits are set",
    };
    match waiting(status).len() {
        0 => set.into(),
        count => {
            let waits = text::plural(count as u64, "agent waits", "agents wait");
            format!("{waits} at a limit · {set}")
        }
    }
}

fn row(app: &mut App, ui: &mut Ui, of: LimitOf<Address>, title: &str) {
    let lines = at(app, &of).lines();
    let about = match lines.is_empty() {
        true => "Nothing is limited.".into(),
        false => lines.join(". "),
    };
    let fixed = super::room_page::fixed(app);
    let pressed = setting(ui, title, &about, |ui| {
        let name = format!("Change the limits for {}", of.words());
        let button = Button::new("Change").named(&name);
        ui.add(button.blocked(fixed.as_deref())).clicked()
    });
    if pressed {
        open(app, of);
    }
}

/// On the page of the room.
pub fn show(app: &mut App, ui: &mut Ui, status: &Status) {
    kit::note(ui, NOTE);
    let here = app.here();
    for mut notice in waiting(status) {
        notice.leads = app.model.is_lead(&notice.agent);
        stopped(app, ui, &here, &notice);
    }
    kit::block(ui, |ui| {
        row(app, ui, LimitOf::Room, "This room");
        row(app, ui, LimitOf::All, "All rooms");
        for one in &status.settings.limits {
            if let LimitOf::Agent(agent) = &one.of {
                row(app, ui, one.of.clone(), &agent.to_string());
            }
        }
    });
    kit::note(ui, ORDER);
}

/// On the page of an agent: what is set, and how much it did.
pub fn of_agent(app: &mut App, ui: &mut Ui, machine: &MachineInfo, who: &Address) {
    let facts = machine.facts.as_ref();
    let facts = facts
        .and_then(|facts| facts.limits.get(&who.agent))
        .cloned();
    if let Some(reached) = facts.as_ref().and_then(|facts| facts.reached.clone()) {
        let notice = LimitNotice {
            agent: who.clone(),
            reached,
            leads: app.model.is_lead(who),
        };
        let here = app.here();
        stopped(app, ui, &here, &notice);
    }
    row(app, ui, LimitOf::Agent(who.clone()), "Its own limits");
    if let Some(facts) = facts {
        let counts = LimitKind::ALL.into_iter();
        let counts = counts.filter_map(|kind| Some(kind.amount(facts.used.of(kind)?)));
        let counts: Vec<_> = counts.collect();
        setting(ui, "Since your last word", &counts.join(", "), |_| {});
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_has_the_same_words() {
        let page = include_str!("../../../murmur-web/page/limits/limits.js");
        for words in [
            NOTE,
            ORDER,
            "Go on once",
            "Change the limit",
            "Nothing is limited.",
            "It is the lead, so the other agents may wait for it too.",
            "Since your last word",
            "Its own limits",
            "Some limits are set",
            "No limit",
        ] {
            assert!(page.contains(words), "{words}");
        }
    }
}
