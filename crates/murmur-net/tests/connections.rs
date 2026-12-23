#![allow(clippy::unwrap_used, clippy::panic)]

use std::{collections::HashSet, sync::Arc};

use murmur_core::MachineId;
use murmur_net::{
    Accepted, Endpoint, MachineKey, Members, NetError, Peer, read_frame, write_frame,
};
use murmur_pair::{Context, Joiner, Verifier};

struct Fixed(HashSet<MachineId>);

impl Members for Fixed {
    fn contains(&self, machine: &MachineId) -> bool {
        self.0.contains(machine)
    }
}

fn key(seed: u8) -> MachineKey {
    MachineKey::from_seed(&[seed; 32]).unwrap()
}

fn endpoint(seed: u8, members: &[u8]) -> Arc<Endpoint> {
    let members = members.iter().map(|&m| key(m).id()).collect();
    let address = "127.0.0.1:0".parse().unwrap();
    Arc::new(Endpoint::bind(address, key(seed), Arc::new(Fixed(members))).unwrap())
}

async fn accept(endpoint: &Endpoint) -> Result<Accepted, NetError> {
    endpoint.accept().await.unwrap().complete().await
}

#[tokio::test]
async fn members_connect_and_know_each_other() {
    let (a, b) = (endpoint(1, &[2]), endpoint(2, &[1]));
    let address = b.local_address().unwrap();
    let (dialled, accepted) = tokio::join!(a.connect(address, key(2).id()), accept(&b));
    let Ok(Accepted::Member(peer)) = accepted else {
        panic!("member was not accepted");
    };
    assert_eq!(peer.id, key(1).id());
    assert_eq!(dialled.unwrap().id, key(2).id());
}

#[tokio::test]
async fn strangers_are_refused_with_a_clear_error() {
    let (stranger, b) = (endpoint(9, &[]), endpoint(2, &[1]));
    let address = b.local_address().unwrap();
    let (dialled, accepted) = tokio::join!(stranger.connect(address, key(2).id()), accept(&b));
    assert_eq!(accepted.unwrap_err(), NetError::NotMember);
    let refused = match dialled {
        Ok(peer) => peer.connection.closed().await.into(),
        Err(error) => error,
    };
    assert_eq!(refused, NetError::NotMember);
}

#[tokio::test]
async fn both_sides_learn_which_version_is_too_old() {
    for here in [true, false] {
        let (a, b) = (endpoint(1, &[2]), endpoint(2, &[1]));
        let address = b.local_address().unwrap();
        let (dialled, accepted) = tokio::join!(a.connect(address, key(2).id()), accept(&b));
        let Ok(Accepted::Member(peer)) = accepted else {
            panic!("member was not accepted");
        };
        peer.close_outdated(here);
        let dialled = dialled.unwrap();
        dialled.connection.closed().await;
        assert_eq!(dialled.end(), Some(NetError::Outdated { here: !here }));
    }
}

#[tokio::test]
async fn an_impostor_at_a_known_address_is_detected() {
    let (a, impostor) = (endpoint(1, &[2]), endpoint(3, &[1]));
    let address = impostor.local_address().unwrap();
    let (dialled, _) = tokio::join!(a.connect(address, key(2).id()), accept(&impostor));
    assert_eq!(dialled.unwrap_err(), NetError::WrongMachine);
}

fn context(peer: &Peer, joiner: MachineId, responder: MachineId) -> Context {
    Context {
        session: [7; 16],
        joiner,
        responder,
        channel: peer.channel_binding().unwrap(),
    }
}

#[tokio::test]
async fn password_pairing_works_over_a_real_connection() {
    const PASSWORD: &str = "correct horse battery";
    let (joining, enrolled) = (endpoint(5, &[]), endpoint(2, &[]));
    let address = enrolled.local_address().unwrap();

    let server = tokio::spawn(async move {
        let Ok(Accepted::Joiner(peer)) = accept(&enrolled).await else {
            panic!("pairing connection was not treated as untrusted");
        };
        let context = context(&peer, peer.id, key(2).id());
        let (mut send, mut receive) = peer.connection.accept_bi().await.unwrap();
        let mut buffer = Vec::new();
        read_frame(&mut receive, &mut buffer).await.unwrap();
        let verifier = Verifier::create(PASSWORD).unwrap();
        let (pending, response) = verifier.respond(&buffer, &context).unwrap();
        write_frame(&mut send, &response).await.unwrap();
        read_frame(&mut receive, &mut buffer).await.unwrap();
        *pending.finish(&buffer).unwrap().as_bytes()
    });

    let peer = joining.connect_to_pair(address).await.unwrap();
    let context = context(&peer, key(5).id(), peer.id);
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    let (joiner, request) = Joiner::start(PASSWORD).unwrap();
    write_frame(&mut send, &request).await.unwrap();
    let mut buffer = Vec::new();
    read_frame(&mut receive, &mut buffer).await.unwrap();
    let (shared, finalization) = joiner.finish(&buffer, &context).unwrap();
    write_frame(&mut send, &finalization).await.unwrap();
    assert_eq!(shared.as_bytes(), &server.await.unwrap());
}
