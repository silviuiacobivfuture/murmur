//! Answers machines that want to join.

use std::sync::Arc;

use murmur_net::{Peer, read_frame, write_frame};
use murmur_pair::{Context, PairError, Verifier};
use murmur_proto::{HostMessage, JoinerMessage, decode, encode};
use quinn::{RecvStream, SendStream};

use crate::{
    DaemonError,
    door::Guest,
    hub::{Hub, now},
    nets,
    shared::{self, PASSWORD},
};

/// Stands for the session in the password exchange when the joiner was not told
/// which one it is. Real IDs are random, so none is all zero.
pub(crate) const UNSEEN: [u8; 16] = [0; 16];

/// Serves one untrusted connection until it closes or misbehaves.
pub(crate) async fn serve(hub: Arc<Hub>, peer: Peer) {
    let address = peer.connection.remote_address();
    let Some((guest, _slot)) = hub.door.enter(&hub.network, address).await else {
        return;
    };
    if let Ok((mut send, mut receive)) = peer.connection.accept_bi().await {
        // The joiner learns the outcome from the answer; nothing more to do.
        let _ = answer(&hub, &peer, guest, &mut send, &mut receive).await;
        let _ = send.finish();
        peer.connection.closed().await;
    }
}

async fn answer(
    hub: &Arc<Hub>,
    peer: &Peer,
    guest: Guest,
    send: &mut SendStream,
    receive: &mut RecvStream,
) -> Result<(), DaemonError> {
    match hear(receive).await? {
        JoinerMessage::Describe => {
            let offer = if guest.own && nets::may_offer(hub) {
                offer(hub)
            } else {
                None
            };
            say(send, &offer.unwrap_or(HostMessage::Nothing)).await
        }
        JoinerMessage::Join { request } => {
            admit(hub, peer, guest, (&request, true), send, receive).await
        }
        // Anyone may try the password, and learns only whether there is a
        // session here. Its name and ID follow once the password is proved.
        JoinerMessage::JoinUnseen { request } => {
            admit(hub, peer, guest, (&request, false), send, receive).await
        }
        JoinerMessage::Prove { .. } => say(send, &HostMessage::Rejected).await,
    }
}

fn offer(hub: &Hub) -> Option<HostMessage> {
    let machine = hub.machine_name(hub.key.id())?;
    hub.with(|active| {
        Ok::<_, DaemonError>(HostMessage::Offer {
            session: active.enrolment.session,
            name: active.enrolment.name.clone(),
            machine,
        })
    })
    .ok()
}

/// `seen` tells whether the joiner knows the session it is about to join.
async fn admit(
    hub: &Arc<Hub>,
    peer: &Peer,
    guest: Guest,
    (request, seen): (&[u8], bool),
    send: &mut SendStream,
    receive: &mut RecvStream,
) -> Result<(), DaemonError> {
    if !hub.has_session() || !nets::may_offer(hub) {
        return say(send, &HostMessage::Nothing).await;
    }
    let attempt = hub.door.attempt(guest, now() / 1000);
    if let Err(PairError::Throttled { retry_after_secs }) = attempt {
        return say(send, &HostMessage::Throttled { retry_after_secs }).await;
    }
    let (session, verifier) = hub.with(|active| {
        let stored = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let (_, bytes) = stored.ok_or(DaemonError::NoSession)?;
        let session = active.enrolment.session;
        Ok::<_, DaemonError>((session, Verifier::from_bytes(&bytes)?))
    })?;
    let context = Context {
        session: if seen { session } else { UNSEEN },
        joiner: peer.id,
        responder: hub.key.id(),
        channel: peer.channel_binding()?,
    };
    let (pending, response) = verifier.respond(request, &context)?;
    say(send, &HostMessage::Challenge { response }).await?;
    let JoinerMessage::Prove { finalization, name } = hear(receive).await? else {
        return say(send, &HostMessage::Rejected).await;
    };
    if pending.finish(&finalization).is_err() {
        return say(send, &HostMessage::Rejected).await;
    }
    hub.door.succeeded(guest);
    hub.update(|engine| engine.admit(peer.id, name, now()))?;
    hub.look.notify_one();
    let (name, founder) = hub.with(|active| {
        let enrolment = &active.enrolment;
        Ok::<_, DaemonError>((enrolment.name.clone(), enrolment.founder))
    })?;
    let welcome = if seen {
        HostMessage::Welcome { founder }
    } else {
        HostMessage::Admitted {
            session,
            name,
            founder,
        }
    };
    say(send, &welcome).await
}

pub(crate) async fn say<T: serde::Serialize>(
    send: &mut SendStream,
    message: &T,
) -> Result<(), DaemonError> {
    let bytes = encode(message).map_err(|_| PairError::Internal)?;
    Ok(write_frame(send, &bytes).await?)
}

pub(crate) async fn hear<T: serde::de::DeserializeOwned>(
    receive: &mut RecvStream,
) -> Result<T, DaemonError> {
    let mut buffer = Vec::new();
    read_frame(receive, &mut buffer).await?;
    decode(&buffer).map_err(|_| murmur_net::NetError::Incompatible.into())
}
