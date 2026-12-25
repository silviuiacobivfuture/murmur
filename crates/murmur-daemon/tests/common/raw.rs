//! A machine that does not follow the rules.

use std::{fs, net::SocketAddr, sync::Arc, time::Duration};

use murmur_core::MachineId;
use murmur_net::{Accepted, Endpoint, MachineKey, Members, NetError, Peer, read_frame};
use murmur_proto::{Greeting, PeerMessage, decode, encode};
use quinn::{RecvStream, SendStream};
use tokio::time::timeout;

use super::Machine;

struct Everyone;

impl Members for Everyone {
    fn contains(&self, _: &MachineId) -> bool {
        true
    }
}

fn key(machine: &Machine) -> MachineKey {
    let seed = fs::read(machine.folder.path().join("data/machine.key")).unwrap();
    MachineKey::from_seed(&seed.try_into().unwrap()).unwrap()
}

pub struct Raw {
    pub endpoint: Endpoint,
}

impl Raw {
    pub fn stranger(seed: u8) -> Self {
        Self::with(MachineKey::from_seed(&[seed; 32]).unwrap())
    }

    /// Takes the place of a machine whose daemon has stopped.
    pub fn instead_of(machine: &Machine) -> Self {
        Self::with(key(machine))
    }

    fn with(key: MachineKey) -> Self {
        let any = "127.0.0.1:0".parse().unwrap();
        let endpoint = Endpoint::bind(any, key, Arc::new(Everyone)).unwrap();
        Self { endpoint }
    }

    pub async fn connect(&self, machine: &Machine, address: SocketAddr) -> Peer {
        let id = key(machine).id();
        self.endpoint.connect(address, id).await.unwrap()
    }

    pub async fn accept(&self) -> Result<Peer, NetError> {
        match self.endpoint.accept().await.unwrap().complete().await? {
            Accepted::Member(peer) | Accepted::Joiner(peer) => Ok(peer),
        }
    }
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

pub fn now() -> u64 {
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    time.unwrap().as_millis() as u64
}

pub async fn closed_within(peer: &Peer, limit: Duration) -> bool {
    timeout(limit, peer.connection.closed()).await.is_ok()
}
