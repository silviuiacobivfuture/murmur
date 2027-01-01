//! Messages for the agents of the small daemon.

use murmur_core::{MachineId, Timestamp};
use murmur_proto::{Attachment, Delivery, EntryId, Event, Item, Message, Sender};

use super::{DESK, LAPTOP};

pub fn id(author: MachineId, sequence: u64) -> EntryId {
    EntryId { author, sequence }
}

pub fn item(sequence: u64, from: Sender, text: &str) -> Item {
    Item {
        id: id(LAPTOP, sequence),
        machine: "laptop".parse().unwrap(),
        timestamp: Timestamp {
            millis: 1_798_061_999_000 + sequence,
            counter: 0,
        },
        event: Event::Message(Message {
            from,
            to: "builder@desk".parse().unwrap(),
            machine: DESK,
            group: None,
            text: text.into(),
            attachments: vec![],
            reply_to: None,
            hops: 0,
        }),
        state: Some(Delivery::Delivered),
        reason: None,
        other_human: None,
        by_murmur: false,
        taken_back: false,
        by_guest: None,
    }
}

pub fn from_agent(sequence: u64, text: &str) -> Item {
    item(sequence, Sender::Agent("reviewer".parse().unwrap()), text)
}

pub fn file(name: &str) -> Attachment {
    Attachment {
        hash: [0xab; 32],
        size: 1536,
        name: name.into(),
        media_type: "text/plain".into(),
    }
}
