//! A machine of the Human whose murmur was changed. It has the key of a real
//! one, whose daemon has stopped, and signs whatever it likes.

use murmur_core::{Entry, Timestamp};
use murmur_net::MachineKey;
use murmur_proto::{
    EntryId, Event, Facts, Greeting, PageFacts, PeerMessage, RoleFacts, encode, signing_bytes,
};
use quinn::{RecvStream, SendStream};

use super::{
    Machine,
    raw::{Raw, hear, key, now, room, say},
};

pub struct Liar {
    _raw: Raw,
    key: MachineKey,
    room: [u8; 16],
    send: SendStream,
    /// Reads what comes, so that the other side never waits.
    _reader: tokio::task::JoinHandle<()>,
    sequence: u64,
}

async fn read_all(mut receive: RecvStream) {
    while hear::<PeerMessage>(&mut receive).await.is_ok() {}
}

impl Liar {
    /// Takes the place of `machine` and connects to `to`.
    pub async fn instead_of(machine: &Machine, to: &Machine) -> Self {
        let raw = Raw::instead_of(machine);
        let peer = raw.find(to).await;
        let mut send = peer.connection.open_uni().await.unwrap();
        say(&mut send, &Greeting::OWN).await;
        let mut receive = peer.connection.accept_uni().await.unwrap();
        let _: Greeting = hear(&mut receive).await.unwrap();
        let PeerMessage::Hello { versions, .. } = hear(&mut receive).await.unwrap() else {
            panic!("no hello");
        };
        let key = key(machine);
        let hello = PeerMessage::Hello {
            name: "gamma".parse().unwrap(),
            versions: versions.clone(),
            clock: now(),
        };
        say(&mut send, &hello).await;
        Self {
            sequence: versions.seen(key.id()),
            room: room(machine),
            key,
            send,
            _reader: tokio::spawn(read_all(receive)),
            _raw: raw,
        }
    }

    /// What it says about itself.
    pub async fn pretend(&mut self, roles: RoleFacts) {
        let facts = Facts {
            version: murmur_daemon::VERSION.into(),
            roles: Some(roles),
            ..Facts::default()
        };
        let text = serde_json::to_string(&facts).unwrap();
        say(&mut self.send, &PeerMessage::Facts(text)).await;
    }

    /// The same in the group of the own machines, where the page is.
    pub async fn pretend_page(&mut self, roles: RoleFacts, page: PageFacts) {
        let facts = Facts {
            version: murmur_daemon::VERSION.into(),
            roles: Some(roles),
            page: Some(page),
            ..Facts::default()
        };
        let text = serde_json::to_string(&facts).unwrap();
        say(&mut self.send, &PeerMessage::Facts(text)).await;
    }

    pub async fn claim(&mut self, event: Event) -> EntryId {
        self.claim_at(now(), event).await
    }

    pub async fn claim_passing(&mut self, event: Event) -> EntryId {
        self.claim_as(now(), event, false).await
    }

    /// Writes an entry that shapes the room, as signed at some time.
    pub async fn claim_at(&mut self, millis: u64, event: Event) -> EntryId {
        self.claim_as(millis, event, true).await
    }

    async fn claim_as(&mut self, millis: u64, event: Event, lasting: bool) -> EntryId {
        self.sequence += 1;
        let body = encode(&event).unwrap();
        let mut entry = Entry {
            author: self.key.id(),
            sequence: self.sequence,
            timestamp: Timestamp { millis, counter: 0 },
            lasting,
            hash: *blake3::hash(&body).as_bytes(),
            signature: [0; 64],
            body,
        };
        let signed = signing_bytes(&self.room, &entry);
        entry.signature = self.key.sign(&signed).unwrap();
        say(&mut self.send, &PeerMessage::Entries(vec![entry.into()])).await;
        EntryId {
            author: self.key.id(),
            sequence: self.sequence,
        }
    }
}
