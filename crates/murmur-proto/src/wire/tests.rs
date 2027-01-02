use super::*;
use crate::{Event, Message, Sender};

const A: MachineId = MachineId([1; 32]);

fn entry() -> Entry {
    let mut signature = [0; 64];
    for (i, byte) in signature.iter_mut().enumerate() {
        *byte = i as u8;
    }
    Entry {
        author: A,
        sequence: 3,
        timestamp: Timestamp {
            millis: 5,
            counter: 1,
        },
        lasting: true,
        hash: [6; 32],
        signature,
        body: b"body".to_vec(),
    }
}

#[test]
fn entries_keep_their_signature_in_transit() {
    let sent = PeerMessage::Entries(vec![entry().into()]);
    let bytes = encode(&sent).unwrap();
    let PeerMessage::Entries(received) = decode(&bytes).unwrap() else {
        panic!("wrong variant");
    };
    assert_eq!(Entry::from(received[0].clone()), entry());
}

#[test]
fn a_message_with_an_invalid_address_does_not_decode() {
    let event = Event::Message(Message {
        from: Sender::User,
        to: "reviewer@laptop".parse().unwrap(),
        machine: A,
        group: None,
        text: "hi".into(),
        attachments: vec![],
        reply_to: None,
        hops: 0,
    });
    let mut bytes = encode(&event).unwrap();
    assert_eq!(decode::<Event>(&bytes), Ok(event));
    let position = bytes.windows(6).position(|w| w == b"laptop").unwrap();
    bytes[position] = b'/';
    assert_eq!(decode::<Event>(&bytes), Err(WireError));
}

#[test]
fn truncated_padded_and_random_input_is_rejected() {
    let bytes = encode(&PeerMessage::Entries(vec![entry().into()])).unwrap();
    for end in 0..bytes.len() {
        assert!(decode::<PeerMessage>(&bytes[..end]).is_err());
    }
    assert!(decode::<PeerMessage>(&[bytes, vec![0]].concat()).is_err());
    assert!(decode::<PeerMessage>(&[0xff; 64]).is_err());
}

#[test]
fn machines_use_the_highest_protocol_they_share() {
    let range = |oldest, newest| Greeting { oldest, newest };
    assert_eq!(range(1, 3).agree(range(2, 5)), Ok(3));
    assert_eq!(range(2, 5).agree(range(1, 3)), Ok(3));
    assert_eq!(range(1, 1).agree(range(2, 3)), Err(Outdated::This));
    assert_eq!(range(2, 3).agree(range(1, 1)), Err(Outdated::Other));
    // Every version must be able to read exactly these bytes.
    assert_eq!(encode(&range(1, 3)).unwrap(), [1, 3]);
}

#[test]
fn a_signature_covers_everything_but_the_body_itself() {
    let base = signing_bytes(&[0; 16], &entry());
    assert_ne!(base, signing_bytes(&[1; 16], &entry()));
    let changes: [fn(&mut Entry); 5] = [
        |entry| entry.author = MachineId([2; 32]),
        |entry| entry.sequence += 1,
        |entry| entry.timestamp.counter += 1,
        |entry| entry.lasting = false,
        |entry| entry.hash[31] ^= 1,
    ];
    for change in changes {
        let mut changed = entry();
        change(&mut changed);
        assert_ne!(base, signing_bytes(&[0; 16], &changed));
    }
    let mut short = entry();
    short.body.clear();
    assert_eq!(base, signing_bytes(&[0; 16], &short));
}

/// 0.8 reads exactly these fields, and a byte more or less ends the connection to it.
#[test]
fn a_colour_changes_nothing_that_an_older_version_reads() {
    let agent = |hue| AgentInfo {
        name: "api".parse().unwrap(),
        title: "t".into(),
        status: crate::AgentStatus::Idle,
        policy: murmur_core::Resolved {
            policy: murmur_core::Policy::Ask,
            source: murmur_core::PolicySource::Default,
        },
        folder: "/f".into(),
        activity: String::new(),
        since: 5,
        hue,
    };
    let sent = |hue| PeerMessage::Agents(vec![agent(hue), agent(hue)]);
    let bytes = encode(&sent(None)).unwrap();
    assert_eq!(encode(&sent(Some(3))).unwrap(), bytes);
    assert_eq!(decode::<PeerMessage>(&bytes).unwrap(), sent(None));
}
