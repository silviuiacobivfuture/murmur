//! A room that two agents were removed from, with old messages to both.

use murmur_proto::{Delivery, EntryId, Event, Item};

use super::{
    State,
    data::{self, DESK, LAPTOP, Letter, MINUTE, item, letter},
};

pub const A1: &str = "a1-lp@desk";
pub const OLD: &str = "old-docs@laptop";
pub const LINE: &str = "Removed agents (2)";

pub fn to(n: u64, ago: u64, whom: &str, text: &str, state: Delivery) -> Item {
    let letter_ = Letter {
        from: None,
        on: "desk",
        to: whom,
        group: None,
        text,
        state,
    };
    letter(n, ago * MINUTE, &letter_)
}

fn rejects(n: u64, ago: u64, message: u64) -> Item {
    let message = EntryId {
        author: DESK,
        sequence: message,
    };
    let state = Delivery::Rejected;
    let event = Event::Progress { message, state };
    item(DESK, "desk", n, ago * MINUTE, event)
}

/// One message to `a1-lp` was denied, and another one was open when it was removed.
/// Nothing is known about why the one to `old-docs` ended.
pub fn room() -> State {
    let mut state = data::busy();
    let removal = |author, machine, agent: &str, n, ago| {
        let event = Event::AgentDismissed {
            machine: author,
            agent: agent.parse().unwrap(),
        };
        item(author, machine, n, ago * MINUTE, event)
    };
    let (read, ended) = (Delivery::Delivered, Delivery::Rejected);
    // Without the weeks of earlier work, or all of this is on a later page.
    state.history.retain(|item| item.id.sequence < 7_000);
    state.history.extend([
        rejects(7_009, 300, 7_004),
        removal(DESK, "desk", "a1-lp", 7_008, 301),
        to(7_004, 310, A1, "Please also check the other links.", ended),
        rejects(7_003, 320, 7_002),
        to(7_002, 330, A1, "Delete the old pages.", ended),
        to(7_001, 340, A1, "Write the page for the offer.", read),
        removal(LAPTOP, "laptop", "old-docs", 7_010, 2_000),
        to(6_001, 2_100, OLD, "Is the guide done?", ended),
    ]);
    state
}
