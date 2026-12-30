//! What agents exchanged with the Human and with others.

use murmur_core::Address;
use murmur_proto::{Answer, Delivery, Event, Item, Question, Sender};

use super::data::{DESK, Letter, MINUTE, item, letter};

/// Whether an agent has a part in an entry.
pub fn is_with(item: &Item, agent: &Address) -> bool {
    let is_author =
        |from: &murmur_core::Label| *from == agent.agent && item.machine == agent.machine;
    match &item.event {
        Event::Message(message) => {
            message.to == *agent || matches!(&message.from, Sender::Agent(from) if is_author(from))
        }
        Event::Answer(answer) => is_author(&answer.from),
        Event::Question(question) => is_author(&question.from),
        _ => false,
    }
}

/// Messages from and to `api-refactor`, newest first. One of them is also in its
/// transcript.
pub fn talks() -> Vec<Item> {
    let own = "api-refactor@desk";
    let said = |n, minutes: u64, from, on, to, text: &str, state| {
        let group = None;
        let letter_ = Letter {
            from,
            on,
            to,
            group,
            text,
            state,
        };
        letter(n, minutes * MINUTE, &letter_)
    };
    let done = Delivery::Delivered;
    let task = "Check that every handler in routes.rs returns the documented error codes.";
    let human = said(9_000, 40, None, "desk", own, task, done);
    let docs =
        "Please also add the new code `page.offline` to the table. <img src=x onerror=alert(1)>";
    let asked = said(9_001, 30, Some("frontend"), "laptop", own, docs, done);
    let long = "The table has it now. Can you check the wording of the new rows before I go on? ";
    let to = "frontend@laptop";
    let queued = Delivery::Queued;
    let told = said(
        9_002,
        20,
        Some("api-refactor"),
        "desk",
        to,
        &long.repeat(9),
        queued,
    );
    let text = "Our client reads these codes too. Please tell us before one goes away.";
    let mut foreign = said(9_003, 12, Some("bench"), "build-box", own, text, done);
    foreign.other_human = Some("Ann".into());
    let answer = Event::Answer(Answer {
        from: "api-refactor".parse().unwrap(),
        to: human.id,
        group: None,
        text: "All 31 codes are documented now.".into(),
    });
    let question = Event::Question(Question {
        from: "api-refactor".parse().unwrap(),
        text: "Should I also remove the two codes that nothing uses?".into(),
        why: "Old clients may still know them".into(),
        options: vec!["Yes".into(), "No".into()],
    });
    vec![
        item(DESK, "desk", 9_005, 3 * MINUTE, question),
        item(DESK, "desk", 9_004, 5 * MINUTE, answer),
        foreign,
        told,
        asked,
        human,
    ]
}
