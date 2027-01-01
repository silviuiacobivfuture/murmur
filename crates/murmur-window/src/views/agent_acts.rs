//! What can be done with an agent or a group besides writing to it. The button with three
//! dots and the right click show the same list, which is made only here.

use eframe::egui::{Context, Id, Pos2, Ui};
use murmur_core::Recipient;

use super::{fleet, machines, starts};
use crate::{
    app::App,
    icons,
    kit::{self, Entry},
    moving,
    overlays::{Overlay, moving::MoveSheet, rename::Rename},
    people,
};

/// What an entry does.
enum Does {
    Talk,
    /// Its page, with what it did.
    Work,
    CopyAddress,
    Open(Box<Overlay>),
    Remove,
    Run(starts::Does),
}

struct Act {
    glyph: &'static str,
    name: &'static str,
    about: &'static str,
    /// Why it cannot be done now.
    blocked: Option<String>,
    does: Does,
}

/// An open menu at the pointer, or beside what has the focus.
#[derive(Clone)]
pub struct Menu {
    pub with: Recipient,
    pub at: Pos2,
    /// In the list of chats a click opens the chat, and elsewhere the page of the agent.
    pub in_chats: bool,
    /// What had the focus when a key opened it, and gets it back.
    pub from: Option<Id>,
    /// The first entry has the focus already.
    pub is_shown: bool,
}

impl Menu {
    pub fn at(with: Recipient, at: Pos2, in_chats: bool) -> Self {
        Self {
            with,
            at,
            in_chats,
            from: None,
            is_shown: false,
        }
    }
}

fn acts(app: &App, with: &Recipient) -> Vec<Act> {
    let found = match with {
        Recipient::Agent(who) => app.model.agent(who).map(|found| (who, found)),
        Recipient::Group(_) => None,
    };
    let blocked = app.model.blocked().map(str::to_owned);
    let theirs = found.and_then(|(_, (machine, _))| people::theirs(machine));
    let own = blocked.clone().or(theirs);
    let mut all = Vec::new();
    let mut add = |[glyph, name, about]: [&'static str; 3], blocked: Option<String>, does| {
        all.push(Act {
            glyph,
            name,
            about,
            blocked,
            does,
        });
    };
    if let Some((who, (machine, agent))) = found {
        let about = "Its chat, roles and settings stay.";
        let rename = Overlay::Rename(Rename::agent(machine, agent));
        let words = [icons::PENCIL_SIMPLE, "Rename", about];
        add(words, own.clone(), Does::Open(Box::new(rename)));
        let moves = Overlay::Move(Box::new(MoveSheet::new(Some(who.clone()), None)));
        let only_room = app.has_one_room().map(str::to_owned);
        let words = [icons::STACK, moving::MOVE, moving::MOVE_ABOUT];
        add(
            words,
            own.clone().or(only_room),
            Does::Open(Box::new(moves)),
        );
        if fleet::can_restart(machine, agent) {
            let about = "Its Claude continues the conversation.";
            let restart = Overlay::Confirm(fleet::restart(who));
            let words = [icons::ARROWS_CLOCKWISE, "Restart", about];
            add(words, blocked.clone(), Does::Open(Box::new(restart)));
        }
        for (what, words) in starts::Does::all(starts::runs(machine, agent)) {
            add(words, blocked.clone(), Does::Run(what));
        }
    }
    if app.model.sorted.thread(with).is_some() {
        let about = "It comes back with a new message.";
        let words = [icons::TRASH, "Remove chat", about];
        add(words, blocked, Does::Remove);
    }
    if let Some((_, (machine, agent))) = found {
        let is_leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
        let leaving = is_leaving.then(|| "murmur removes it when its machine is back".to_owned());
        let about = "Its Claude keeps running and can join again.";
        let dismiss = Overlay::Confirm(machines::dismiss(machine, &agent.name));
        let words = [icons::TRASH, "Remove from the room", about];
        add(words, own.or(leaving), Does::Open(Box::new(dismiss)));
    }
    all
}

/// What comes first at the pointer: the place itself, and the address.
fn first(app: &App, menu: &Menu) -> Vec<Act> {
    let act = |[glyph, name, about]: [&'static str; 3], does| Act {
        glyph,
        name,
        about,
        blocked: None,
        does,
    };
    let mut all = Vec::new();
    let is_there = matches!(&menu.with, Recipient::Agent(who) if app.model.agent(who).is_some());
    if is_there && !menu.in_chats {
        let words = [icons::WRENCH, "Open", "What it did, and how it is set."];
        all.push(act(words, Does::Work));
    }
    let about = match menu.with {
        Recipient::Agent(_) => "Its messages.",
        Recipient::Group(_) => "The messages to all of them.",
    };
    all.push(act([icons::CHAT_TEXT, "Open the chat", about], Does::Talk));
    let about = match menu.with {
        Recipient::Agent(_) => "As name@machine.",
        Recipient::Group(_) => "As you write it to an agent.",
    };
    let words = [icons::COPY, "Copy its address", about];
    all.push(act(words, Does::CopyAddress));
    all
}

fn entries(all: &[Act]) -> Vec<Entry<'_>> {
    all.iter()
        .map(|act| Entry {
            glyph: act.glyph,
            name: act.name,
            about: act.about,
            blocked: act.blocked.as_deref(),
        })
        .collect()
}

fn carry_out(app: &mut App, with: &Recipient, does: Does) {
    match does {
        Does::Talk => app.write_to(with.clone()),
        Does::Open(overlay) => app.overlay = Some(*overlay),
        Does::Remove => app.remove_talk(with.clone(), false),
        Does::CopyAddress => {
            app.talk.copy = Some(with.to_string());
            app.notices.done(format!("Copied {with}"), None);
        }
        Does::Work | Does::Run(_) => {
            let Recipient::Agent(who) = with else { return };
            match does {
                Does::Run(what) => what.carry_out(app, who.clone()),
                _ => app.open_agent(who.clone()),
            }
        }
    }
}

/// The button with three dots in an open chat and on the page of an agent.
pub fn button(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let mut all = acts(app, with);
    if all.is_empty() {
        return;
    }
    let name = format!("More for {with}");
    if let Some(chosen) = kit::action_menu(ui, "talk menu", &name, &entries(&all)) {
        carry_out(app, with, all.swap_remove(chosen).does);
    }
}

/// The menu of a right click. Returns it while it stays open.
pub fn at_pointer(app: &mut App, ctx: &Context, mut menu: Menu) -> Option<Menu> {
    let mut all = first(app, &menu);
    all.extend(acts(app, &menu.with));
    let mut is_open = true;
    let takes_focus = menu.from.is_some() && !menu.is_shown;
    let chosen = kit::actions_at(ctx, menu.at, &mut is_open, takes_focus, &entries(&all));
    menu.is_shown = true;
    if let Some(chosen) = chosen {
        carry_out(app, &menu.with, all.swap_remove(chosen).does);
        return None;
    }
    if !is_open && let Some(from) = menu.from {
        ctx.memory_mut(|memory| memory.request_focus(from));
    }
    is_open.then_some(menu)
}
