//! Connections that break while a machine comes in.

use murmur_net::MachineKey;
use murmur_pair::{Context, Joiner};
use murmur_proto::{HostMessage, Invitation, JoinerMessage, Request, Secret};

use super::humans::{code, invite};
use crate::common::{
    PASSWORD, pair,
    raw::{Raw, hear, say},
};

/// Uses an invitation as a daemon does. Returns the last answer, or nothing if
/// it goes away before that arrives.
async fn prove(seed: u8, code: &Secret, stays: bool) -> Option<HostMessage> {
    let invitation: Invitation = code.0.parse().unwrap();
    let raw = Raw::stranger(seed);
    let (through, room) = (invitation.through, Some(&invitation.room));
    let peer = raw.endpoint.connect_to_pair(through, room).await.unwrap();
    let (mut send, mut receive) = peer.connection.open_bi().await.unwrap();
    let (joiner, request) = Joiner::start(&invitation.password().0).unwrap();
    let id = invitation.id;
    say(&mut send, &JoinerMessage::UseInvitation { id, request }).await;
    let response = match hear(&mut receive).await.unwrap() {
        HostMessage::Challenge { response } => response,
        other => return Some(other),
    };
    let context = Context {
        room: [0; 16],
        joiner: MachineKey::from_seed(&[seed; 32]).unwrap().id(),
        responder: peer.id,
        channel: peer.channel_binding().unwrap(),
    };
    let (_, finalization) = joiner.finish(&response, &context).unwrap();
    let name = "gamma".parse().unwrap();
    say(&mut send, &JoinerMessage::Prove { finalization, name }).await;
    if !stays {
        // The other machine has it before this end is gone.
        let _ = send.finish();
        let _ = send.stopped().await;
        return None;
    }
    Some(hear(&mut receive).await.unwrap())
}

/// The invitation is used, but the machine does not know that it was let in.
#[tokio::test(flavor = "multi_thread")]
async fn a_machine_that_did_not_hear_the_answer_can_use_its_invitation_again() {
    let (a, _b) = pair().await;
    let code = code(&a, invite(Some("bo"), Some("ann"), Some(PASSWORD))).await;
    assert_eq!(prove(7, &code, false).await, None);
    a.until("it was let in", |s| s.machines.len() == 3).await;
    assert!(a.status().await.invitations.is_empty());

    let again = prove(7, &code, true).await;
    assert!(
        matches!(again, Some(HostMessage::Admitted { .. })),
        "{again:?}"
    );
    assert_eq!(a.status().await.machines.len(), 3);
    // Nobody else can.
    assert_eq!(prove(8, &code, true).await, Some(HostMessage::NoInvitation));
    // Nor does it lead back in once the Human removed them.
    let human = "bo".parse().unwrap();
    a.ask(Request::RemoveHuman { human }).await.unwrap();
    assert_eq!(prove(7, &code, true).await, Some(HostMessage::NoInvitation));
    assert_eq!(a.status().await.machines.len(), 2);
}
