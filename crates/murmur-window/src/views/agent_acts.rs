//! What can be done with an agent or a group besides writing to it. The button with three
//! dots and the right click show the same list, which is made only here.

use eframe::egui::{Context, Id, Pos2, Ui};
use murmur_core::Recipient;
use murmur_proto::ClaudeScreen;

use super::{fleet, machines, plan, starts, tuning};
use crate::{
    app::App,
    driving::Later,
    icons,
    kit::{self, Entry},
    moving,
    overlays::{
        Overlay,
        moving::{LEAD_STAYS, MoveSheet},
        rename::Rename,
    },
    people,
};

/// What an entry does.
enum Does {
    Talk,
    /// Its page, with what it did.
    Work,
    Settings,
    CopyAddress,
    Open(Box<Overlay>),
    Remove,
    Run(starts::Does),
    /// Its model and its effort.
    Tune,
    /// Opens the panel with this part first.
    Show(ClaudeScreen),
    Later(Later),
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
    /// What had the focus when a key opened it, and gets it back.
    pub from: Option<Id>,
    /// The first entry has the focus already.
    pub is_shown: bool,
}

impl Menu {
    pub fn at(with: Recipient, at: Pos2) -> Self {
        Self {
            with,
            at,
            from: None,
            is_shown: false,
        }
    }
}

/// The same as the commands of these names in Claude Code.
fn driven() -> [([&'static str; 3], Does); 7] {
    let compact = "A summary takes the place of its conversation (/compact).";
    let fresh = "It forgets this one and keeps its name, tasks and notes (/clear).";
    let usage = "Its context, your plan and the cost (/usage).";
    let status = "Its model, folder, account and MCP servers (/status).";
    let servers = "What gives it more tools (/mcp).";
    let memory = "The files that tell it how to work (/memory).";
    let skills = "What it can do on a word of yours (/skills).";
    [
        (
            [icons::ARROWS_DOWN_UP, "Compact", compact],
            Does::Later(Later::Compact),
        ),
        (
            [icons::PLUS, "New conversation", fresh],
            Does::Later(Later::Fresh),
        ),
        (
            [icons::COINS, "Usage", usage],
            Does::Show(ClaudeScreen::Usage),
        ),
        (
            [icons::CLIPBOARD_TEXT, "Status", status],
            Does::Show(ClaudeScreen::Status),
        ),
        (
            [icons::WRENCH, "MCP servers", servers],
            Does::Show(ClaudeScreen::Servers),
        ),
        (
            [icons::FILE, "CLAUDE.md", memory],
            Does::Show(ClaudeScreen::Memory),
        ),
        (
            [icons::LIGHTNING, "Skills", skills],
            Does::Show(ClaudeScreen::Skills),
        ),
    ]
}

fn acts(app: &App, with: &Recipient) -> Vec<Act> {
    let found = match with {
        Recipient::Agent(who) => app.model.agent(who).map(|found| (who, found)),
        Recipient::Group(_) => None,
    };
    let blocked = app.model.blocked().map(str::to_owned);
    let theirs = found.and_then(|(_, (machine, _))| people::theirs(machine));
    let own = blocked.clone().or(theirs);
    let leads = found.is_some_and(|(who, _)| app.model.is_lead(who));
    let stays = leads.then(|| LEAD_STAYS.to_owned());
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
        let words = [icons::STACK, moving::MOVE, moving::MOVE_ABOUT];
        add(
            words,
            own.clone().or(stays.clone()),
            Does::Open(Box::new(moves)),
        );
        if !machine.is_foreign {
            let words = [
                icons::LIGHTNING,
                "Model and effort",
                "Which model it uses, and how hard it thinks.",
            ];
            add(words, blocked.clone(), Does::Tune);
            for (words, does) in driven() {
                add(words, blocked.clone(), does);
            }
        }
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
        let about = "Only from this list. Nothing is deleted, and a new message shows it again.";
        let words = [icons::X, "Hide chat", about];
        add(words, blocked, Does::Remove);
    }
    if let Some((_, (machine, agent))) = found {
        let is_leaving = app.model.outbox.is_leaving(machine.id, &agent.name);
        let leaving = is_leaving.then(|| "murmur removes it when its machine is back".to_owned());
        let about = "Its Claude keeps running and can join again.";
        let dismiss = Overlay::Confirm(machines::dismiss(machine, &agent.name));
        let words = [icons::TRASH, "Remove from the room", about];
        add(
            words,
            own.or(stays).or(leaving),
            Does::Open(Box::new(dismiss)),
        );
    }
    all
}

/// What comes first at the pointer: the place itself, and the address.
fn first(app: &App, with: &Recipient) -> Vec<Act> {
    let act = |[glyph, name, about]: [&'static str; 3], does| Act {
        glyph,
        name,
        about,
        blocked: None,
        does,
    };
    let mut all = Vec::new();
    let about = match with {
        Recipient::Agent(_) => "Its messages.",
        Recipient::Group(_) => "The messages to all of them.",
    };
    all.push(act([icons::CHAT_TEXT, "Open the chat", about], Does::Talk));
    if let Recipient::Agent(who) = with
        && app.model.agent(who).is_some()
    {
        let is_foreign = app
            .machine_of(who)
            .is_some_and(|machine| machine.is_foreign);
        // What an agent does stays with its owner, so the same view has less.
        let see = match is_foreign {
            true => [
                icons::ARROWS_LEFT_RIGHT,
                "See its messages with others",
                "Only its owner sees its work.",
            ],
            false => [
                icons::WRENCH,
                "See its work",
                "What it did, and what it does now.",
            ],
        };
        all.push(act(see, Does::Work));
        let about = "Role, project, text, and who can write to it.";
        all.push(act(
            [icons::GEAR, "Open its settings", about],
            Does::Settings,
        ));
    }
    let about = match with {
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
        Does::Show(first) => {
            if let Some(seat) = app.seat(with) {
                plan::open(app, seat, first);
            }
        }
        Does::Later(later) => {
            if let Some(seat) = app.seat(with) {
                app.look_then(seat, later);
            }
        }
        Does::Tune => {
            if let Some(seat) = app.seat(with) {
                tuning::open(app, seat, murmur_proto::TuneOf::Agent);
            }
        }
        Does::Work | Does::Settings | Does::Run(_) => {
            let Recipient::Agent(who) = with else { return };
            match does {
                Does::Run(what) => what.carry_out(app, who.clone()),
                Does::Settings => app.open_about(who.clone()),
                _ => app.open_agent(who.clone()),
            }
        }
    }
}

/// The button with three dots in an open chat and on the page of an agent.
pub fn button(app: &mut App, ui: &mut Ui, with: &Recipient) {
    let mut all = first(app, with);
    all.extend(acts(app, with));
    let name = format!("More for {with}");
    if let Some(chosen) = kit::action_menu(ui, "talk menu", &name, &entries(&all)) {
        carry_out(app, with, all.swap_remove(chosen).does);
    }
}

/// The menu of a right click. Returns it while it stays open.
pub fn at_pointer(app: &mut App, ctx: &Context, mut menu: Menu) -> Option<Menu> {
    let mut all = first(app, &menu.with);
    all.extend(acts(app, &menu.with));
    let mut is_open = true;
    let takes_focus = menu.from.is_some() && !menu.is_shown;
    let entries = entries(&all);
    let chosen = kit::actions_at(ctx, menu.at, &mut is_open, takes_focus, &entries, |ui| {
        let who = app.model.look_with(&menu.with);
        kit::indented(ui, 12.0, |ui| {
            kit::line(ui, 30.0, |ui| {
                kit::who_mark(ui, who.whose, &app.model.title_of(&menu.with));
                kit::owner_mark(ui, &who);
            });
        });
    });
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
