//! Machines of several people on one net.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use murmur_proto::{HostMessage, JoinerMessage, NetAnswer, NetQuestion};

use super::{
    Addresses, Machine,
    raw::{Raw, hear, say},
};

/// Each address, and whose it is.
pub type Near = Arc<Mutex<Vec<(SocketAddr, String)>>>;

impl Machine {
    pub async fn start_near(near: &Near, account: &str) -> Self {
        let mut machine = Self::start(&Addresses::default()).await;
        machine.stop().await;
        machine.near = Some((near.clone(), account.to_owned()));
        machine.resume().await;
        machine
    }
}

/// What a changed murmur asks. `None` if it gets no answer.
pub async fn ask_as_stranger(address: SocketAddr, question: &NetQuestion) -> Option<NetAnswer> {
    let raw = Raw::stranger(42);
    let peer = raw.endpoint.connect_to_pair(address, None).await.unwrap();
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    let text = serde_json::to_string(question).unwrap();
    say(&mut send, &JoinerMessage::Net(text)).await;
    match hear(&mut receive).await.unwrap() {
        HostMessage::Net(text) => Some(serde_json::from_str(&text).unwrap()),
        _ => None,
    }
}
