//! What the Human wrote to a subagent, in the same frame as other messages.

use murmur_proto::{Event, Item, Sender};

use super::HOOK_BUDGET;
use crate::{ids, text};

/// Oldest first. Empty if there is nothing.
pub(crate) fn to_subagent(items: &[Item]) -> String {
    let mut out = String::new();
    for item in items {
        // The daemon gives no others.
        let Event::ToSubagent { message, .. } = &item.event else {
            continue;
        };
        if message.from != Sender::User || item.other_human.is_some() {
            continue;
        }
        out += &format!(
            "<murmur-message id=\"{}\" sender=\"human\" from=\"the Human, on {}\" \
             to=\"you, a subagent of {}\" sent=\"{}\">\n",
            ids::short(item.id),
            item.machine,
            message.to,
            text::utc(item.timestamp.millis),
        );
        out += "Written by the Human in murmur, for you alone, while you work. The Human is the \
                user of the agent that started you, which has not seen this. Take it into \
                account in your task now. In your last message, say that the Human wrote this to you \
                in murmur, and what you did about it, because that agent does not know it.\n";
        out += &text::block(&message.text, HOOK_BUDGET).text;
        out += "\n</murmur-message>\n";
    }
    out
}
