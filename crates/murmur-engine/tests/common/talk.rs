//! Humans and agents that write to each other, and what a handover says of it.

use murmur_engine::{Draft, Engine};
use murmur_proto::{EntryId, MAX_HANDOVER, Sender};

use super::draft;

pub fn say(engine: &mut Engine, from: Option<&str>, to: &str, text: &str, now: u64) -> EntryId {
    let draft = Draft {
        together: from.is_none(),
        ..draft(text.into())
    };
    write(engine, from, to, draft, now)
}

pub fn write(engine: &mut Engine, from: Option<&str>, to: &str, draft: Draft, now: u64) -> EntryId {
    let from = from.map_or(Sender::User, |name| Sender::Agent(name.parse().unwrap()));
    engine.send(from, &to.parse().unwrap(), draft, now).unwrap()[0].id
}

/// Gives an agent everything that is ready.
pub fn read(engine: &mut Engine, session: &str, now: u64) {
    let items = engine.ready(session, false).unwrap().into_iter();
    let ids: Vec<_> = items.map(|item| item.id).collect();
    engine.delivered(session, &ids, now).unwrap();
}

/// Ends a turn with an answer to the Human.
pub fn answer(engine: &mut Engine, session: &str, text: &str, now: u64) {
    engine.turn(session, true, false, None, None, now).unwrap();
    assert!(engine.answer(session, text, now).unwrap());
    engine
        .turn(session, false, false, Some(text), None, now)
        .unwrap();
}

pub fn told(engine: &Engine) -> String {
    let text = engine.handover(MAX_HANDOVER).unwrap();
    assert!(text.len() <= MAX_HANDOVER);
    text
}

/// The lines of one section.
pub fn part<'a>(text: &'a str, title: &str) -> &'a str {
    let start = text.find(&format!("\n# {title}"));
    let rest = &text[start.unwrap_or_else(|| panic!("no {title} in {text}")) + 1..];
    rest.split_once("\n# ").map_or(rest, |(part, _)| part)
}
