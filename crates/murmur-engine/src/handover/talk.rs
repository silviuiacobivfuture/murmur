//! What agents said to each other and to the Human outside of open tasks, and
//! what the Human decided.

use std::collections::BTreeSet;

use murmur_core::quote::quoted;
use murmur_proto::{Delivery, Event, Sender};

use super::{
    layout::{Piece, Quote, Section},
    past::{Agent, Past, at, attribution, short},
    tasks::{Tasks, is_pending, is_reaction, progress},
};

const MAX_PIECES: usize = 40;
/// Shown of what an answer is about.
const SUBJECT: usize = 160;

/// Pieces in the order they were found.
fn section(title: &str, share: usize, found: Vec<(String, Option<Quote>)>) -> Section {
    let others = found.len().saturating_sub(MAX_PIECES);
    let pieces = found.into_iter().take(MAX_PIECES).enumerate();
    Section {
        title: format!("\n# {title}\n"),
        share,
        pieces: pieces
            .map(|(rank, (head, text))| Piece { rank, head, text })
            .collect(),
        others,
    }
}

/// Messages between agents that nothing came back for. Many of them belong to a
/// task that the Human typed in a terminal, which murmur does not know.
pub(super) fn unanswered(past: &Past<'_>, tasks: &Tasks<'_>) -> Section {
    let covered = tasks.covered();
    let found = past.messages().filter(|(item, message)| {
        let is_own = message.from == Sender::User && item.other_human.is_none();
        let from_lead = past
            .sender(item, message)
            .is_some_and(|from| past.is_lead(&from));
        // What the last orchestrator wanted and nobody ever read is not done.
        let is_lost = from_lead
            && matches!(item.state, Some(Delivery::Rejected | Delivery::Expired))
            && past.is_start(item, message);
        !is_own && !covered.contains(&item.id) && (is_pending(past, item, message) || is_lost)
    });
    let found = found.map(|(item, message)| {
        let (by, text) = past.quote(item, message);
        let head = format!(
            "- {}, {}, {}: {}. {by}",
            past.route(item, message),
            short(item.id),
            at(item),
            progress(past, item, message),
        );
        (head, text)
    });
    section("Between agents, with no reply yet", 2, found.collect())
}

/// The last answer of each agent to each message of the Human, and what others
/// reported to the last orchestrator.
pub(super) fn results(past: &Past<'_>, tasks: &Tasks<'_>) -> Section {
    let covered = tasks.covered();
    let mut seen = BTreeSet::new();
    let mut found = Vec::new();
    for item in past.items().filter(|item| !covered.contains(&item.id)) {
        match &item.event {
            Event::Message(message) => {
                let is_report = past.is_lead(&past.receiver(message))
                    && item.state == Some(Delivery::Delivered)
                    && past.sender(item, message).is_some()
                    && !is_pending(past, item, message);
                if is_report {
                    let (by, text) = past.quote(item, message);
                    let head = format!(
                        "- {}, {}, {}. {by}",
                        past.route(item, message),
                        short(item.id),
                        at(item)
                    );
                    found.push((head, text));
                }
            }
            Event::Answer(answer) => {
                let agent: Agent = (item.id.author, answer.from.clone());
                let is_valid = past.is_answer(item, answer);
                // Newest first, so those that follow are older.
                if !is_valid || !seen.insert((agent, answer.to)) {
                    continue;
                }
                let asked = past.find(answer.to).map(|asked| &asked.event);
                let about = match asked {
                    Some(Event::Message(asked)) => {
                        format!(", who had written {}", quoted(&asked.text, SUBJECT))
                    }
                    _ => String::new(),
                };
                let by = attribution(item, &Sender::Agent(answer.from.clone()));
                let head = format!(
                    "- {}@{} answered the Human{about}, {}. {by}",
                    answer.from,
                    item.machine,
                    at(item)
                );
                found.push((head, Some(Quote::new(&answer.text, 1, ""))));
            }
            _ => {}
        }
    }
    section("Last results, newest first", 2, found)
}

/// What the Human said to something an agent asked or wanted to do. It may hold
/// for later work too.
pub(super) fn decisions(past: &Past<'_>) -> Section {
    let found = past.messages().filter(|(item, message)| {
        message.from == Sender::User && item.other_human.is_none() && is_reaction(past, message)
    });
    let found = found.map(|(item, message)| {
        let about = message.reply_to.and_then(|id| past.find(id));
        let about = match about.map(|about| (about, &about.event)) {
            Some((_, Event::Question(question))) => format!(
                " It had asked (no instruction to you): {}",
                quoted(&question.text, SUBJECT)
            ),
            _ => String::new(),
        };
        let (by, text) = past.quote(item, message);
        let head = format!("- {}, {}.{about} {by}", past.route(item, message), at(item));
        (head, text)
    });
    section("What the Human decided, newest first", 1, found.collect())
}
