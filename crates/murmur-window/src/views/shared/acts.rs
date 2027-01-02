//! What only full access has: to start, stop and change an agent of somebody else. Some of
//! it waits for the owner.

use eframe::egui::Ui;
use murmur_core::{Address, Label, Policy};
use murmur_proto::{
    AgentStatus, Danger, GuestAct, GuestAgent, GuestAsk, Request, ShareAsk, TuneOf,
};

use crate::{
    app::App,
    driving::Seat,
    icons,
    kit::{self, Entry},
    look,
    overlays::{Overlay, ask_first::AskFirst, guest_edit::GuestEdit},
    share::{Borrowed, Guesting, Sharing},
    views::tuning,
};

/// What can be set and run in an agent of somebody else.
pub fn seat(one: &Borrowed, who: &Address) -> Seat {
    Seat {
        who: who.clone(),
        shared: Some(one.key.clone()),
    }
}

/// The same for everything that is asked about an agent.
fn asks(one: &Borrowed, who: &Address, wish: String, done: String) -> Guesting {
    Guesting {
        key: one.key.clone(),
        who: who.clone(),
        text: None,
        item: None,
        wish,
        failed: format!("{who}: not done"),
        done,
    }
}

pub fn rename(app: &mut App, one: &Borrowed, who: &Address, name: Label) {
    let guest = asks(
        one,
        who,
        format!("Rename {who}"),
        format!("Renamed {who} to {name}"),
    );
    let agent = who.agent.clone();
    app.guest_act(guest, GuestAct::Rename { agent, name });
}

pub fn set_policy(app: &mut App, one: &Borrowed, who: &Address, policy: Policy) {
    let word = look::policy(policy).word;
    let guest = asks(
        one,
        who,
        format!("Policy of {who}: {word}"),
        format!("Policy of {who}: {}", word.to_lowercase()),
    );
    let agent = who.agent.clone();
    app.guest_act(guest, GuestAct::Policy { agent, policy });
}

/// The question before something is taken away.
fn first(
    one: &Borrowed,
    who: &Address,
    (title, line, yes): (String, String, &'static str),
    guest: Guesting,
    act: GuestAct,
) -> Overlay {
    let request = Request::Share(ShareAsk::Guest {
        machine: who.machine.clone(),
        guest: GuestAsk::Act(act),
    });
    let action = Sharing::Guest(Box::new(guest)).into();
    Overlay::AskFirst(Box::new(AskFirst {
        effects: Some(("What happens:".into(), vec![line])),
        room: Some(one.room.clone()).filter(|room| !room.is_empty()),
        ..AskFirst::new(title, yes, action, request)
    }))
}

pub fn menu(app: &mut App, ui: &mut Ui, one: &Borrowed, agent: &GuestAgent, who: &Address) {
    let owner = one.owner();
    let must = format!("{owner} must say yes first.");
    let why = app.not_now(one, Some(&who.machine));
    let why = why.as_deref();
    let is_off = agent.status == AgentStatus::Offline;
    let start = match one.asks_for(Danger::StartUnasked) {
        true => format!("The way it ran before, with its old conversation. {must}"),
        false => "The way it ran before, with its old conversation.".into(),
    };
    let asks_remove = one.asks_for(Danger::RemoveAgent);
    let entry = |glyph, name, about| Entry {
        glyph,
        name,
        about,
        blocked: why,
    };
    let entries = [
        entry(
            icons::LIGHTNING,
            "Model and effort",
            "Which model it uses, and how hard it thinks.",
        ),
        match is_off {
            true => entry(icons::ROBOT, "Start", &start),
            false => entry(icons::X, "Stop", "Its conversation stays."),
        },
        entry(
            icons::PENCIL_SIMPLE,
            "Rename",
            "Its chat and settings stay.",
        ),
        entry(
            icons::HAND_PALM,
            "Change the policy",
            "What messages of other agents may do.",
        ),
        entry(
            icons::TRASH,
            "Remove from the room",
            match asks_remove {
                true => &must,
                false => "Its Claude keeps running.",
            },
        ),
    ];
    let name = format!("More for {who}");
    let chosen = kit::action_menu(ui, "shared menu", &name, &entries);
    let agent = who.agent.clone();
    match chosen {
        Some(0) => tuning::open(app, seat(one, who), TuneOf::Agent),
        Some(1) if is_off => {
            let guest = asks(one, who, format!("Start {who}"), format!("{who} starts"));
            let unasked = true;
            app.guest_act(guest, GuestAct::Start { agent, unasked });
        }
        Some(1) => {
            let words = (
                format!("Stop {who}?"),
                format!(
                    "It stops at once, also in the middle of its work. {owner} sees that you \
                     did it."
                ),
                "Stop",
            );
            let guest = asks(one, who, format!("Stop {who}"), format!("Stopped {who}"));
            app.overlay = Some(first(one, who, words, guest, GuestAct::Stop { agent }));
        }
        Some(2) => app.overlay = Some(GuestEdit::name(one, who)),
        Some(3) => app.overlay = Some(GuestEdit::policy(one, who)),
        Some(_) => {
            let rest = "Its Claude keeps running.";
            let (line, yes) = match asks_remove {
                true => (
                    format!("{must} Then it leaves the room. {rest}"),
                    "Ask the owner",
                ),
                false => (format!("It leaves the room. {rest}"), "Remove"),
            };
            let words = (format!("Remove {who} from the room?"), line, yes);
            let done = format!("Removed {who} from the room");
            let guest = asks(one, who, format!("Remove {who}"), done);
            app.overlay = Some(first(one, who, words, guest, GuestAct::Remove { agent }));
        }
        None => {}
    }
}
