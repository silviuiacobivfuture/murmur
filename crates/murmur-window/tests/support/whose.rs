//! A room in which each kind of writer says something: the lead, an agent of this Human,
//! one of bob, bob as a guest of this Human, and the Human.

use murmur_proto::{Delivery, Event, Item};

use super::{
    State,
    data::{Letter, MINUTE, letter},
    people,
};

fn said(n: u64, ago: u64, from: Option<&str>, on: &str, to: &str, text: &str) -> Item {
    let letter_ = Letter {
        from,
        on,
        to,
        group: None,
        text,
        state: Delivery::Delivered,
    };
    letter(n, ago * MINUTE, &letter_)
}

fn answers(mut item: Item, other: &Item) -> Item {
    if let Event::Message(message) = &mut item.event {
        message.reply_to = Some(other.id);
    }
    item
}

/// Everything is in the chat with `reviewer@desk`, who leads.
pub fn room() -> State {
    let mut state = people::shared();
    state.status.lead = Some("reviewer@desk".parse().unwrap());
    let lead = "reviewer@desk";
    let task = "Please plan the work on the login page with api-refactor@desk and \
                frontend@laptop.";
    let mine = said(8_001, 50, None, "desk", lead, task);
    let text = "I have a plan: first the handler, then the page. frontend@laptop, can you \
                take the page?";
    let plan = said(8_002, 45, Some("reviewer"), "desk", "frontend@laptop", text);
    let text = "Yes, I begin now.";
    let yes = said(8_003, 41, Some("frontend"), "laptop", lead, text);
    let yes = Item {
        other_human: Some("bob".into()),
        ..answers(yes, &plan)
    };
    let text = "The handler is done, all tests pass.";
    let done = said(8_004, 30, Some("api-refactor"), "desk", lead, text);
    let text = "Please wait with the release until Monday.";
    let guest = Item {
        by_guest: Some("bob".into()),
        ..said(8_005, 20, None, "desk", lead, text)
    };
    let text = "Good. Then merge it.";
    let last = answers(said(8_006, 10, None, "desk", lead, text), &done);
    state
        .history
        .splice(0..0, [last, guest, done, yes, plan, mine]);
    state
}
