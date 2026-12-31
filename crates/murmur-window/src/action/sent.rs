//! How a message fares that was just sent.

use std::borrow::Cow;

use murmur_core::Recipient;
use murmur_proto::Reply;

use crate::{model::Model, text};

/// How a message fares that was written again.
pub(super) fn again(model: &Model, reply: &Reply) -> String {
    match reply {
        Reply::Sent { messages } => match messages.as_slice() {
            [one] => sent(model, &Recipient::Agent(one.to.clone()), reply),
            many => format!(
                "Sent again to {}",
                text::plural(many.len() as u64, "agent", "agents")
            ),
        },
        _ => "Sent again".into(),
    }
}

pub(super) fn sent(model: &Model, to: &Recipient, reply: &Reply) -> String {
    let Reply::Sent { messages } = reply else {
        return format!("Sent to {to}");
    };
    match messages.as_slice() {
        [] => format!("Nobody received it: no agent is in {to}"),
        [one] => format!(
            "To {}: {}",
            one.to,
            model.delivery(one.state, &one.to).0.word.to_lowercase()
        ),
        many => {
            let mut counts: Vec<(Cow<'static, str>, u64)> = Vec::new();
            for message in many {
                let word = model.delivery(message.state, &message.to).0.word;
                match counts.iter_mut().find(|(known, _)| *known == word) {
                    Some((_, count)) => *count += 1,
                    None => counts.push((word, 1)),
                }
            }
            let parts: Vec<_> = counts
                .iter()
                .map(|(word, count)| format!("{count} {}", word.to_lowercase()))
                .collect();
            format!("To {to}: {}", parts.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::action::Action;
    use murmur_core::MachineId;
    use murmur_proto::{Delivery, EntryId, Sent};

    #[test]
    fn a_message_to_a_group_counts_each_state() {
        let messages = [Delivery::Delivered, Delivery::Queued, Delivery::Delivered]
            .into_iter()
            .map(|state| Sent {
                id: EntryId {
                    author: MachineId([0; 32]),
                    sequence: 1,
                },
                to: "a@b".parse().unwrap(),
                state,
            })
            .collect();
        let text = Action::Send("@web".parse().unwrap())
            .succeeded(&Model::new(), &Reply::Sent { messages });
        assert_eq!(text, "To @web: 2 delivered, 1 queued");
    }
}
