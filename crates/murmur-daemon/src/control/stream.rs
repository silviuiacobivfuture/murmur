//! A key of murmur that arrived at the machine in front of the Human, while Moonlight shows
//! another one of their machines there. That one does what the key does, in its own window.
//!
//! The asking machine only names what Moonlight shows. The other one finds out for itself
//! whether it is that machine, and whether somebody sees it in a stream now. What was copied
//! never comes back, only how much it was.

use std::{
    collections::VecDeque,
    net::{IpAddr, UdpSocket},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_proto::{ControlReply, KeyAct, LocalAsk, PeerControl, Pressed, StreamOf};
use tokio::{task::JoinSet, time::timeout};

use super::{Target, program};
use crate::{
    ControlError, DaemonError,
    clients::By,
    house::House,
    hub::{Hub, lock},
    human,
};

/// The Human waits for the key.
const PATIENCE: Duration = Duration::from_secs(5);
/// As many keys as somebody presses who is in a hurry.
const MOST: usize = 30;
const WINDOW: Duration = Duration::from_secs(60);

/// In `Runner`: when others pressed keys here.
#[derive(Default)]
pub(super) struct Keys(Mutex<VecDeque<Instant>>);

impl Keys {
    fn count(&self, now: Instant) -> Result<(), ControlError> {
        let mut times = lock(&self.0);
        times.retain(|at| now.saturating_duration_since(*at) < WINDOW);
        if times.len() >= MOST {
            return Err(ControlError::Busy);
        }
        times.push_back(now);
        Ok(())
    }
}

/// For the key on this machine.
pub(super) async fn press(
    house: &House,
    act: KeyAct,
    of: StreamOf,
    by: &By,
) -> Result<ControlReply, DaemonError> {
    // An agent would act in the windows of another machine, and the page has no keys.
    if by.is_agent || by.is_page || !of.is_valid() {
        return Err(ControlError::NotOffered.into());
    }
    let (hub, target) = find(house, &of).await?;
    let ask = PeerControl::Press { act, of };
    let reply = target.ask(&hub, ask, None).await;
    match reply.map_err(|error| error.or_away(target.away()))? {
        ControlReply::Pressed { done, .. } => Ok(ControlReply::Pressed {
            machine: target.name,
            done,
        }),
        _ => Err(murmur_net::NetError::Incompatible.into()),
    }
}

/// The one machine that says it is the one. With two of them it is not sure.
async fn find(house: &House, of: &StreamOf) -> Result<(Arc<Hub>, Target), DaemonError> {
    let mut asked = JoinSet::new();
    for room in house.rooms() {
        let hub = room.hub.clone();
        let own = hub.key.id();
        let machines = hub.with(|active| {
            let engine = &active.engine;
            let machines = engine.machines().into_iter();
            let others = machines.filter(|(id, _)| *id != own && engine.is_same_human(*id));
            Ok::<_, DaemonError>(others.collect::<Vec<_>>())
        });
        for (id, name) in machines.unwrap_or_default() {
            let (hub, of, target) = (hub.clone(), of.clone(), Target { id, name });
            asked.spawn(async move {
                let ask = PeerControl::Streams(of);
                let answer = timeout(PATIENCE, target.ask(&hub, ask, None)).await;
                let answer = match answer {
                    Ok(Ok(ControlReply::Streams { is_it })) => Ok(is_it),
                    Ok(Ok(_)) => Err(murmur_net::NetError::Incompatible.into()),
                    Ok(Err(error)) => Err(error.or_away(target.away())),
                    Err(_) => Err(target.away()),
                };
                (hub, target, answer)
            });
        }
    }
    let (mut found, mut problem) = (Vec::new(), None);
    for (hub, target, answer) in asked.join_all().await {
        match answer {
            Ok(true) => found.push((hub, target)),
            Ok(false) => {}
            // Away or too old, so it could not say that it is the one.
            Err(error) if of.has_name(target.name.as_str()) || is_about_stream(&error) => {
                problem = Some(error);
            }
            Err(_) => {}
        }
    }
    // The same machine can be in several rooms.
    found.sort_by(|(_, one), (_, other)| one.name.as_str().cmp(other.name.as_str()));
    found.dedup_by(|(_, one), (_, other)| one.name == other.name);
    match (found.pop(), found.is_empty()) {
        (Some(one), true) => Ok(one),
        (None, _) if let Some(problem) = problem => Err(problem),
        _ => Err(ControlError::NoStream.into()),
    }
}

/// Only the machine that Moonlight shows says this.
fn is_about_stream(error: &DaemonError) -> bool {
    error.failure().code.starts_with("stream.")
}

/// For another machine of the Human.
pub(super) async fn answer(
    house: &House,
    hub: &Hub,
    act: Option<KeyAct>,
    of: &StreamOf,
) -> Result<ControlReply, DaemonError> {
    let is_it = of.is_valid() && is_this(hub, of);
    let Some(act) = act else {
        if is_it {
            // Fails if nobody sees it in a stream now, or the Human wants no keys from there.
            program::ask(house, LocalAsk::InStream { act: None }).await?;
        }
        return Ok(ControlReply::Streams { is_it });
    };
    if !is_it {
        return Err(ControlError::NoStream.into());
    }
    house.program.keys.count(Instant::now())?;
    let reply = program::ask(house, LocalAsk::InStream { act: Some(act) }).await?;
    Ok(ControlReply::Pressed {
        machine: human::own_name(hub)
            .parse()
            .map_err(|_| DaemonError::NoRoom)?,
        done: reply.pressed.unwrap_or(Pressed::default()),
    })
}

fn is_this(hub: &Hub, of: &StreamOf) -> bool {
    of.has_name(&human::own_name(hub)) || of.addresses.iter().any(|address| is_own(*address))
}

/// The system gives a socket only an address of its own.
fn is_own(address: IpAddr) -> bool {
    let is_for_all = address.is_loopback() || address.is_unspecified() || address.is_multicast();
    !is_for_all && UdpSocket::bind((address, 0)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_that_every_machine_has_says_nothing() {
        for address in ["127.0.0.1", "::1", "0.0.0.0", "224.0.0.1", "192.0.2.7"] {
            assert!(!is_own(address.parse().unwrap()), "{address}");
        }
    }

    #[test]
    fn keys_come_no_faster_than_from_a_person() {
        let (keys, now) = (Keys::default(), Instant::now());
        for _ in 0..MOST {
            keys.count(now).unwrap();
        }
        assert_eq!(keys.count(now), Err(ControlError::Busy));
        assert_eq!(keys.count(now + WINDOW), Ok(()));
    }
}
