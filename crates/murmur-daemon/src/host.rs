//! Answers machines that want to join.

use std::sync::Arc;

use murmur_core::MachineId;
use murmur_net::{Peer, read_frame, write_frame};
use murmur_pair::{Context, PairError, Verifier};
use murmur_proto::{HostMessage, HumanId, JoinerMessage, decode, encode};
use quinn::{RecvStream, SendStream};

use crate::{
    DaemonError, around,
    door::{self, Guest},
    house::House,
    hub::{Hub, now},
    invite, nets, own,
    shared::{self, PASSWORD},
};

/// Stands for the room in the password exchange when the joiner was not told
/// which one it is. Real IDs are random, so none is all zero.
pub(crate) const UNSEEN: [u8; 16] = [0; 16];

/// Serves one untrusted connection until it closes or misbehaves.
pub(crate) async fn serve(house: &House, hub: &Arc<Hub>, peer: Peer) {
    let address = peer.connection.remote_address();
    let Some((guest, _slot)) = hub.door.enter(&hub.network, address).await else {
        return;
    };
    if let Ok((mut send, mut receive)) = peer.connection.accept_bi().await {
        // The joiner learns the outcome from the answer; nothing more to do.
        let _ = answer((house, hub), &peer, guest, &mut send, &mut receive).await;
        let _ = send.finish();
        peer.connection.closed().await;
    }
}

async fn answer(
    (house, hub): (&House, &Arc<Hub>),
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
        JoinerMessage::DescribeAll => {
            let rooms = house.rooms().into_iter().filter(|_| guest.own);
            let offered = rooms.filter(|room| nets::may_offer(&room.hub));
            let offers = offered.filter_map(|room| match offer(&room.hub)? {
                HostMessage::Offer {
                    room,
                    name,
                    machine,
                } => Some((room, name, machine)),
                _ => None,
            });
            say(send, &HostMessage::Offers(offers.collect())).await
        }
        JoinerMessage::DescribeOwn => {
            let found = own::found_here(house, guest.own);
            say(send, &found.unwrap_or(HostMessage::Nothing)).await
        }
        JoinerMessage::Net(question) => {
            let asker = (peer.id, peer.connection.remote_address());
            say(
                send,
                &around::answer(house, asker, guest.own, &question).await,
            )
            .await
        }
        JoinerMessage::Join { request } => {
            admit(hub, peer, guest, (&request, By::Password), send, receive).await
        }
        // Anyone may try the password, and learns only whether there is a
        // room here. Its name and ID follow once the password is proved.
        JoinerMessage::JoinUnseen { request } => {
            admit(hub, peer, guest, (&request, By::Unseen), send, receive).await
        }
        JoinerMessage::UseInvitation { id, request } => {
            admit(
                hub,
                peer,
                guest,
                (&request, By::Invitation(id)),
                send,
                receive,
            )
            .await
        }
        JoinerMessage::Prove { .. } => say(send, &HostMessage::Rejected).await,
    }
}

fn offer(hub: &Hub) -> Option<HostMessage> {
    // Those who were invited have no password that others could join with.
    verifier(hub, By::Password, hub.key.id()).ok()??;
    let machine = hub.machine_name(hub.key.id())?;
    hub.with(|active| {
        Ok::<_, DaemonError>(HostMessage::Offer {
            room: active.enrolment.room,
            name: active.room_name(),
            machine,
        })
    })
    .ok()
}

/// What a joiner has to prove that it knows.
#[derive(Clone, Copy, PartialEq)]
enum By {
    Password,
    /// It was not told which room this is.
    Unseen,
    /// The secret of this invitation.
    Invitation([u8; 8]),
}

/// `None` if there is nothing to prove, because this was not offered.
fn verifier(hub: &Hub, by: By, joiner: MachineId) -> Result<Option<Vec<u8>>, DaemonError> {
    if let By::Invitation(id) = by {
        return invite::verifier(hub, &id, joiner);
    }
    // An invited Human does not have the password, and only invites.
    hub.with(|active| {
        let stored = shared::load::<Vec<u8>>(&active.engine, PASSWORD)?;
        let is_owners = active.engine.is_owners();
        let verifier = stored.map(|(_, bytes)| bytes);
        Ok::<_, DaemonError>(verifier.filter(|_| is_owners))
    })
}

async fn admit(
    hub: &Arc<Hub>,
    peer: &Peer,
    guest: Guest,
    (request, by): (&[u8], By),
    send: &mut SendStream,
    receive: &mut RecvStream,
) -> Result<(), DaemonError> {
    if !hub.is_in_room() || !nets::may_offer(hub) {
        return say(send, &HostMessage::Nothing).await;
    }
    match door::attempt(hub, guest) {
        Err(DaemonError::Pair(PairError::Throttled { retry_after_secs })) => {
            return say(send, &HostMessage::Throttled { retry_after_secs }).await;
        }
        counted => counted?,
    }
    let Some(verifier) = verifier(hub, by, peer.id)? else {
        let answer = match by {
            By::Invitation(_) => HostMessage::NoInvitation,
            By::Password | By::Unseen => HostMessage::Nothing,
        };
        return say(send, &answer).await;
    };
    let verifier = Verifier::from_bytes(&verifier)?;
    let room = hub.room_id().ok_or(DaemonError::NoRoom)?;
    let context = Context {
        room: if by == By::Password { room } else { UNSEEN },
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
    door::succeeded(hub, guest)?;
    match by {
        By::Invitation(id) => {
            // Somebody else may have used it in the meantime.
            if !invite::redeem(hub, peer, &id, name)? {
                return say(send, &HostMessage::NoInvitation).await;
            }
        }
        By::Password | By::Unseen => hub.update(|engine| engine.admit(peer.id, name, now()))?,
    }
    hub.look.notify_one();
    let (name, founder, human) = hub.with(|active| {
        let enrolment = &active.enrolment;
        let human = active.engine.human_of(peer.id);
        Ok::<_, DaemonError>((active.room_name(), enrolment.founder, human))
    })?;
    let welcome = if by == By::Password {
        HostMessage::Welcome { founder }
    } else if let Some(human) = human.filter(|human| *human != HumanId(peer.id)) {
        HostMessage::AdmittedAs {
            room,
            name,
            founder,
            human,
        }
    } else {
        HostMessage::Admitted {
            room,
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
