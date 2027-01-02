//! A machine that does not follow the rules.

use std::{
    fs,
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use murmur_core::{Entry, MachineId, Timestamp};
use murmur_net::{Accepted, Endpoint, MachineKey, Members, NetError, Peer, Port, read_frame};
use murmur_proto::{Event, Greeting, PeerMessage, WireEntry, decode, encode, signing_bytes};
use quinn::{RecvStream, SendStream};
use tokio::time::timeout;

use super::Machine;

struct Everyone;

impl Members for Everyone {
    fn contains(&self, _: &MachineId) -> bool {
        true
    }
}

/// Of its room, or of the group of the Human's machines.
pub fn data(machine: &Machine) -> PathBuf {
    let data = machine.folder.path().join("data");
    if !machine.as_own {
        return data;
    }
    // It can have stopped on the way to another group. Then there are two places, and
    // murmur goes on with the newest one that is ready.
    let places = fs::read_dir(data.join("own")).unwrap();
    let places = places.map(|place| place.unwrap().path());
    let ready = places.filter(|place| place.join("session.json").exists());
    ready.max().unwrap()
}

pub(super) fn key(machine: &Machine) -> MachineKey {
    let seed = fs::read(data(machine).join("machine.key")).unwrap();
    MachineKey::from_seed(&seed.try_into().unwrap()).unwrap()
}

/// The room a machine is in, or none it could be in.
pub fn room(machine: &Machine) -> [u8; 16] {
    #[derive(serde::Deserialize)]
    struct Stored {
        #[serde(rename = "session")]
        room: [u8; 16],
    }
    let json = fs::read(data(machine).join("session.json"));
    let stored = json.map(|json| serde_json::from_slice::<Stored>(&json).unwrap());
    stored.map_or([0; 16], |stored| stored.room)
}

/// Makes a machine whose daemon has stopped forget where the others are, in its room and
/// in the group of the Human's machines.
pub fn forget_addresses(machine: &Machine) {
    let data = machine.folder.path().join("data");
    let own = fs::read_dir(data.join("own")).into_iter().flatten();
    let places = own.map(|place| place.unwrap().path()).chain([data]);
    for place in places.filter(|place| place.join("session.json").exists()) {
        // What cannot be read counts as nothing.
        store_in(&place).set_setting("addresses", &[]).unwrap();
    }
}

/// Changes a setting of a machine whose daemon has stopped.
pub fn set<T: serde::Serialize>(machine: &Machine, name: &str, value: &T) {
    let bytes = encode(value).unwrap();
    store(machine).set_setting(name, &bytes).unwrap();
}

/// The mark of the password of a machine whose daemon has stopped. It tells this to all
/// machines of the same Human in the room.
pub fn mark(machine: &Machine) -> [u8; 32] {
    let bytes = store(machine).setting("verifier").unwrap().unwrap();
    let (_, verifier): (u64, Vec<u8>) = decode(&bytes).unwrap();
    *blake3::hash(&verifier).as_bytes()
}

/// Leaves a password that nobody proved, as 0.6.0 could.
pub fn set_unproven(machine: &Machine, password: &str) {
    let verifier = murmur_pair::Verifier::create(password).unwrap();
    let changed = now();
    let bytes = verifier.to_bytes().to_vec();
    set(machine, "verifier", &(changed, bytes));
    set(machine, "password_unproven", &(changed, changed));
}

fn store(machine: &Machine) -> murmur_store::Store {
    store_in(&data(machine))
}

fn store_in(data: &Path) -> murmur_store::Store {
    #[derive(serde::Deserialize)]
    struct Stored {
        storage_key: [u8; 32],
    }
    let json = fs::read(data.join("session.json")).unwrap();
    let stored: Stored = serde_json::from_slice(&json).unwrap();
    murmur_store::Store::open(&data.join("murmur.db"), &stored.storage_key).unwrap()
}

/// The state of a machine whose daemon has stopped.
pub fn engine(machine: &Machine) -> murmur_engine::Engine {
    #[derive(serde::Deserialize)]
    struct Stored {
        founder: MachineId,
    }
    let json = fs::read(data(machine).join("session.json")).unwrap();
    let Stored { founder } = serde_json::from_slice(&json).unwrap();
    let room = murmur_engine::RoomId {
        id: room(machine),
        founder,
    };
    murmur_engine::Engine::open(store(machine), key(machine), room).unwrap()
}

pub struct Raw {
    pub endpoint: Endpoint,
}

impl Raw {
    pub fn stranger(seed: u8) -> Self {
        Self::with(MachineKey::from_seed(&[seed; 32]).unwrap(), None)
    }

    /// Takes the place of a machine whose daemon has stopped.
    pub fn instead_of(machine: &Machine) -> Self {
        Self::with(key(machine), Some(room(machine)))
    }

    fn with(key: MachineKey, room: Option<[u8; 16]>) -> Self {
        let any = "127.0.0.1:0".parse().unwrap();
        let port = Port::bind(any).unwrap();
        let endpoint = port.open(key, Arc::new(Everyone));
        endpoint.serve(room.as_ref());
        Self { endpoint }
    }

    pub fn id_of(machine: &Machine) -> MachineId {
        key(machine).id()
    }

    pub async fn connect(&self, machine: &Machine, address: SocketAddr) -> Peer {
        let id = key(machine).id();
        let room = room(machine);
        self.endpoint.connect(address, &room, id).await.unwrap()
    }

    /// Connects wherever it is. Others are, or were, at some of the addresses.
    pub async fn find(&self, machine: &Machine) -> Peer {
        let (room, id) = (room(machine), key(machine).id());
        let addresses = machine.addresses.lock().unwrap().clone();
        for address in addresses {
            let connect = self.endpoint.connect(address, &room, id);
            let limit = Duration::from_secs(1);
            if let Ok(Ok(peer)) = timeout(limit, connect).await {
                return peer;
            }
        }
        panic!("it is nowhere");
    }

    pub async fn accept(&self) -> Result<Peer, NetError> {
        let handshake = self.endpoint.port().accept().await.unwrap();
        match handshake.complete().await?.accepted {
            Accepted::Member(peer) | Accepted::Joiner(peer) => Ok(peer),
        }
    }
}

/// Entries of a machine whose daemon has stopped, `after` the last one that it
/// wrote.
pub fn entries(machine: &Machine, after: u64, events: &[Event]) -> Vec<WireEntry> {
    let (key, room) = (key(machine), room(machine));
    let entry = |(sequence, event)| {
        let body = encode(event).unwrap();
        let mut entry = Entry {
            author: key.id(),
            sequence,
            timestamp: Timestamp {
                millis: now(),
                counter: sequence as u32,
            },
            // The other kinds that tests write are deleted one day. An entry that says
            // something else about its kind is refused.
            lasting: matches!(
                event,
                Event::MachineRemoved { .. }
                    | Event::ChangeAsked { .. }
                    | Event::Main { .. }
                    | Event::RoleAsked { .. }
            ),
            hash: *blake3::hash(&body).as_bytes(),
            signature: [0; 64],
            body,
        };
        entry.signature = key.sign(&signing_bytes(&room, &entry)).unwrap();
        entry.into()
    };
    (after + 1..).zip(events).map(entry).collect()
}

pub async fn say<T: serde::Serialize>(send: &mut SendStream, message: &T) {
    let bytes = encode(message).unwrap();
    murmur_net::write_frame(send, &bytes).await.unwrap();
}

pub async fn hear<T: serde::de::DeserializeOwned>(receive: &mut RecvStream) -> Result<T, NetError> {
    let mut buffer = Vec::new();
    read_frame(receive, &mut buffer).await?;
    Ok(decode(&buffer).unwrap())
}

/// Opens the message streams as a member would.
async fn greet(peer: &Peer, own: Greeting) -> (SendStream, RecvStream) {
    let mut send = peer.connection.open_uni().await.unwrap();
    say(&mut send, &own).await;
    let mut receive = peer.connection.accept_uni().await.unwrap();
    let theirs: Greeting = hear(&mut receive).await.unwrap();
    assert_eq!(theirs, Greeting::OWN);
    (send, receive)
}

/// As `hello`, with what the other side says then. `None` if it closes the connection,
/// such as while it still has an older one.
pub async fn try_hello(peer: &Peer) -> Option<(SendStream, RecvStream, PeerMessage)> {
    let mut send = peer.connection.open_uni().await.ok()?;
    let hello = PeerMessage::Hello {
        name: "beta".parse().unwrap(),
        versions: Default::default(),
        clock: now(),
    };
    for frame in [encode(&Greeting::OWN), encode(&hello)] {
        let frame = frame.unwrap();
        murmur_net::write_frame(&mut send, &frame).await.ok()?;
    }
    let mut receive = peer.connection.accept_uni().await.ok()?;
    let theirs: Greeting = hear(&mut receive).await.ok()?;
    assert_eq!(theirs, Greeting::OWN);
    let first = hear(&mut receive).await.ok()?;
    Some((send, receive, first))
}

/// Exchanges greetings and says that nothing is known yet.
pub async fn hello(peer: &Peer) -> (SendStream, RecvStream) {
    hello_as(peer, Greeting::OWN).await
}

/// As `hello`, as a version that speaks other protocols.
pub async fn hello_as(peer: &Peer, own: Greeting) -> (SendStream, RecvStream) {
    let (mut send, receive) = greet(peer, own).await;
    let hello = PeerMessage::Hello {
        name: "beta".parse().unwrap(),
        versions: Default::default(),
        clock: now(),
    };
    say(&mut send, &hello).await;
    (send, receive)
}

/// What 0.2.1 says about itself: nothing about roles, nor about what was read.
pub async fn say_old_facts(send: &mut SendStream) {
    let facts = r#"{"version":"0.2.1","subagents":{},"restartable":[]}"#;
    say(send, &PeerMessage::Facts(facts.into())).await;
}

pub fn now() -> u64 {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    time.unwrap().as_millis() as u64
}

pub async fn closed_within(peer: &Peer, limit: Duration) -> bool {
    timeout(limit, peer.connection.closed()).await.is_ok()
}
