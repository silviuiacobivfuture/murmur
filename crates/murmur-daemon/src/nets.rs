//! Keeps the session on its own net, and switches this machine to another one.
//!
//! Who accepts a connection is strict: this machine must be on the session's
//! net. Who dials may be on any trusted net. A machine that was off while the
//! session moved can so reach one that knows, and learn of it. Two machines on
//! a net that is not the session's never connect.

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use murmur_core::{Label, MachineId};
use murmur_engine::Engine;
use murmur_proto::{FoundNet, NetChange, NetId, Nets, Secret};
use murmur_tailnet::{Client, Profile, TAILSCALE_SERVER, TailnetError};
use tokio::time::{Instant, sleep};

use crate::{
    DaemonError, guard,
    hub::{Hub, lock, now},
    shared,
};

/// Which profile of this machine's client leads to which net. Not shared.
const PROFILES: &str = "net_profiles";
/// How long the client may take to be on the other network.
const SWITCHED: Duration = Duration::from_secs(20);
const PAUSE: Duration = Duration::from_millis(300);

/// Looks up the network this machine is on, and wakes what depends on it.
pub(crate) async fn refresh(hub: &Hub) -> Option<NetId> {
    let found = identify(hub).await.ok();
    let changed = std::mem::replace(&mut *lock(&hub.active_net), found.clone()) != found;
    if changed {
        hub.changed();
    }
    found
}

async fn identify(hub: &Hub) -> Result<NetId, DaemonError> {
    let client = client(hub)?;
    let (status, server) = tokio::join!(client.status(), client.control_url());
    let id = NetId {
        server: server?,
        tailnet: status?.tailnet,
    };
    if id.is_valid() {
        Ok(id)
    } else {
        Err(TailnetError::Unreadable("the network has no name".into()).into())
    }
}

fn client(hub: &Hub) -> Result<&Client, DaemonError> {
    hub.network.client().ok_or(DaemonError::NetUnidentified)
}

fn ask<T>(hub: &Hub, question: impl FnOnce(&Engine) -> Option<T>) -> Option<T> {
    let answer = hub.with(|active| Ok::<_, DaemonError>(question(&active.engine)));
    answer.ok().flatten()
}

/// Why this machine does not work with the others now, if that is so.
pub(crate) fn problem(engine: &Engine, here: Option<&NetId>) -> Option<DaemonError> {
    let session = engine.session_net()?;
    if here != Some(session) {
        let name = engine.net_name(session);
        return Some(DaemonError::OtherNet {
            session: name.map_or_else(|| session.tailnet.clone(), Into::into),
            here: here.map(|id| engine.net_name(id).map_or(id.tailnet.clone(), Into::into)),
        });
    }
    if !engine.may_connect(engine.id()) {
        return Some(DaemonError::NotOnNet(engine.net_name(session)?));
    }
    None
}

/// Whether to connect to other machines from here.
pub(crate) fn may_dial(hub: &Hub) -> bool {
    let here = lock(&hub.active_net).clone();
    let refused = ask(hub, |engine| {
        let session = engine.session_net()?;
        let trusted = here.is_some_and(|id| id == *session || engine.net_name(&id).is_some());
        (!trusted).then_some(())
    });
    refused.is_none()
}

/// Whether to go on with a new connection.
pub(crate) fn may_link(hub: &Hub, machine: MachineId, dialled: bool) -> bool {
    let here = lock(&hub.active_net).clone();
    let refused = ask(hub, |engine| {
        let session = engine.session_net()?;
        let right = dialled || here.as_ref() == Some(session);
        (!right || !engine.may_connect(machine)).then_some(())
    });
    refused.is_none()
}

/// Whether a connection may go on. After the session moved it still does, so
/// that every machine that is online hears of it.
pub(crate) fn may_stay(hub: &Hub, machine: MachineId) -> bool {
    ask(hub, |engine| (!engine.may_connect(machine)).then_some(())).is_none()
}

/// Whether this machine tells others about the session.
pub(crate) fn may_offer(hub: &Hub) -> bool {
    may_link(hub, hub.key.id(), false)
}

pub(crate) async fn nets(hub: &Hub) -> Result<Nets, DaemonError> {
    let here = refresh(hub).await;
    // The client tells this only to root and its operator.
    let profiles = match hub.network.client() {
        Some(client) => client.profiles().await.unwrap_or_default(),
        None => Vec::new(),
    };
    hub.with(|active| {
        let engine = &active.engine;
        let known = remember(engine, here.as_ref(), &profiles)?;
        let found = |profile: &Profile| {
            let id = known.iter().find(|(_, known)| **known == profile.id);
            let name = match id {
                Some((id, _)) => engine.net_name(id),
                // Trusted on another machine, and never used on this one.
                None => only(engine.nets().into_iter(), |net| {
                    net.id.tailnet == profile.tailnet
                })
                .map(|net| net.name),
            };
            FoundNet {
                tailnet: profile.tailnet.clone(),
                nickname: profile.nickname.clone(),
                is_active: profile.selected,
                trusted: name,
            }
        };
        Ok::<_, DaemonError>(Nets {
            trusted: engine.nets(),
            session: engine.session_net().and_then(|id| engine.net_name(id)),
            found: profiles.iter().map(found).collect(),
            active: here.clone(),
        })
    })
}

type Known = BTreeMap<NetId, String>;

/// Notes which profile is the active net.
fn remember(
    engine: &Engine,
    here: Option<&NetId>,
    profiles: &[Profile],
) -> Result<Known, DaemonError> {
    let mut known: Known = shared::load(engine, PROFILES)?.map_or_else(Known::new, |(_, it)| it);
    let active = profiles.iter().find(|profile| profile.selected);
    if let (Some(here), Some(active)) = (here, active)
        && known.get(here) != Some(&active.id)
    {
        known.retain(|_, id| *id != active.id);
        known.insert(here.clone(), active.id.clone());
        shared::save_here(engine, PROFILES, &known)?;
    }
    Ok(known)
}

/// Carries out a change. Each one needs the session password.
pub(crate) async fn change(
    hub: &Arc<Hub>,
    change: NetChange,
    password: Secret,
) -> Result<bool, DaemonError> {
    guard::check_password(hub, password).await?;
    match change {
        NetChange::Add { name } => {
            // Its profile is noted too, to come back to it later.
            let here = nets(hub).await?.active;
            let here = here.ok_or(DaemonError::NetUnidentified)?;
            hub.update(|engine| engine.name_net(here, name, now()))?;
        }
        NetChange::Rename { net, name } => hub.update(|engine| {
            let id = engine.find_net(&net)?;
            engine.name_net(id, name, now())
        })?,
        NetChange::Remove { net } => hub.update(|engine| engine.forget_net(&net, now()))?,
        NetChange::Allow {
            net,
            machine,
            allowed,
        } => hub.update(|engine| engine.allow_on_net(&net, &machine, allowed, now()))?,
        NetChange::Move { net } => hub.update(|engine| engine.move_session(&net, now()))?,
        NetChange::Use { net } => return switch(hub, &net).await,
    }
    hub.look.notify_one();
    Ok(false)
}

/// Returns whether the network changed. Everything has to be opened again then.
async fn switch(hub: &Hub, name: &Label) -> Result<bool, DaemonError> {
    let wanted = hub.with(|active| active.engine.find_net(name))?;
    if refresh(hub).await.as_ref() == Some(&wanted) {
        return Ok(false);
    }
    let allowed = hub.with(|active| {
        Ok::<_, DaemonError>(active.engine.may_work_on(active.engine.id(), &wanted))
    })?;
    if !allowed {
        return Err(DaemonError::NotOnNet(name.clone()));
    }
    let client = client(hub)?;
    let profiles = client.profiles().await?;
    let here = lock(&hub.active_net).clone();
    let known = hub.with(|active| remember(&active.engine, here.as_ref(), &profiles))?;
    let is_there = |id: &&String| profiles.iter().any(|profile| profile.id == **id);
    let target = match known.get(&wanted).filter(is_there) {
        Some(id) => id.clone(),
        None => guess(&profiles, &wanted).ok_or_else(|| no_login(name, &wanted))?,
    };
    let arrived = match client.switch(&target).await {
        Ok(()) => arrive(hub, &wanted, here.as_ref()).await,
        Err(error) => Err(error),
    };
    if !matches!(arrived, Ok(true)) {
        // The other login may be out of date, or lead elsewhere. Without the
        // way back this machine could be out of reach.
        if let Some(before) = profiles.iter().find(|profile| profile.selected) {
            let _ = client.switch(&before.id).await;
            refresh(hub).await;
        }
        arrived?;
        return Err(no_login(name, &wanted));
    }
    let profiles = client.profiles().await.unwrap_or_default();
    hub.with(|active| remember(&active.engine, Some(&wanted), &profiles))?;
    Ok(true)
}

/// Waits until the client is on another network than before, and returns
/// whether it is the wanted one.
async fn arrive(hub: &Hub, wanted: &NetId, before: Option<&NetId>) -> Result<bool, TailnetError> {
    let started = Instant::now();
    loop {
        let found = refresh(hub).await;
        if found.as_ref() == Some(wanted) {
            return Ok(true);
        }
        if found.is_some() && found.as_ref() != before || started.elapsed() > SWITCHED {
            return Ok(false);
        }
        sleep(PAUSE).await;
    }
}

/// A net that was trusted on another machine was never active here. Only one
/// profile may have its name, and what it leads to is checked afterwards.
fn guess(profiles: &[Profile], wanted: &NetId) -> Option<String> {
    let profile = only(profiles.iter(), |p| p.tailnet == wanted.tailnet)?;
    Some(profile.id.clone())
}

/// The one that matches, unless several do.
fn only<T>(items: impl Iterator<Item = T>, matches: impl Fn(&T) -> bool) -> Option<T> {
    let mut found = items.filter(|item| matches(item));
    let first = found.next()?;
    found.next().is_none().then_some(first)
}

fn no_login(name: &Label, net: &NetId) -> DaemonError {
    DaemonError::NoLogin {
        net: name.clone(),
        server: (net.server != TAILSCALE_SERVER).then(|| net.server.clone()),
    }
}

/// What to call the network that a new session begins on.
pub(crate) fn suggested(net: &NetId) -> Option<Label> {
    if net.server == TAILSCALE_SERVER {
        return "tailscale".parse().ok();
    }
    let host = net.server.split("://").last()?;
    let host = host.split([':', '/']).next()?;
    let name: String = host.split('.').next()?.to_lowercase();
    name.parse().or_else(|_| "private".parse()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(server: &str) -> NetId {
        NetId {
            server: server.into(),
            tailnet: "example.com".into(),
        }
    }

    #[test]
    fn new_nets_have_a_readable_name() {
        for (server, name) in [
            (TAILSCALE_SERVER, "tailscale"),
            ("https://headscale.example.com:8443", "headscale"),
            ("https://HS.example.com/x", "hs"),
            ("https://[::1]", "private"),
        ] {
            assert_eq!(suggested(&net(server)).unwrap().as_str(), name);
        }
    }

    #[test]
    fn a_guess_needs_a_single_candidate() {
        let profile = |id: &str, tailnet: &str| Profile {
            id: id.into(),
            nickname: String::new(),
            tailnet: tailnet.into(),
            account: String::new(),
            selected: false,
        };
        let wanted = net("https://a.example");
        let mut profiles = vec![profile("1", "other"), profile("2", "example.com")];
        assert_eq!(guess(&profiles, &wanted).as_deref(), Some("2"));
        profiles.push(profile("3", "example.com"));
        assert_eq!(guess(&profiles, &wanted), None);
    }
}
