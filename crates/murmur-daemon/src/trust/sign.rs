//! Signing for the machines that ask. Only the machine that serves the page does it,
//! and only for the Human's own ones.
//!
//! - **Who asks** is known from the connection, which proves the machine's key.
//! - **For which address** as well: that is where the connection comes from, and the
//!   tailnet lets nobody send from the address of another machine. What the machine
//!   says about its page has to agree with it.
//! - **For which name**: the one that Tailscale here knows for this address.

use std::{
    collections::{BTreeMap, HashMap},
    net::IpAddr,
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use murmur_cert::{Issued, Place, is_near, is_public_key, issue};
use murmur_core::MachineId;
use murmur_proto::{PageAuthority, SignedFor};
use murmur_tailnet::Status;
use tokio::task::block_in_place;

use super::address_of;
use crate::{
    DaemonError, Network,
    hub::{Hub, lock},
    plane::may_share,
};

/// Each authority has to be installed on each phone. So machines that ask at almost
/// the same time get one together.
const SETTLE: Duration = Duration::from_secs(3);
/// One that changes its question all the time, or never asks, must not keep the others
/// waiting.
const LONGEST: Duration = Duration::from_secs(30);
/// Certificates for one machine in a day. One that always asks for more is broken,
/// or worse.
const MAX_A_DAY: usize = 4;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The public half of its key, in base64, and its address.
type Asked = (String, IpAddr);

#[derive(Default)]
pub(super) struct Signer {
    /// For those that do not say yet that they have it. If the daemon restarts, they
    /// still ask.
    signed: Vec<SignedFor>,
    waiting: Option<Waiting>,
    given: HashMap<MachineId, Vec<Instant>>,
}

struct Waiting {
    asked: BTreeMap<MachineId, Asked>,
    /// Since when it is exactly these.
    since: Instant,
    /// Since when anybody waits.
    first: Instant,
}

impl Signer {
    pub(super) fn signed(&self) -> &[SignedFor] {
        &self.signed
    }

    /// `own` is what this machine itself needs. Returns when to look again, if
    /// somebody waits.
    pub(super) async fn look(
        &mut self,
        hub: &Hub,
        own: Option<Asked>,
    ) -> Result<Option<Duration>, DaemonError> {
        let (mut asked, is_late) = others(hub)?;
        asked.extend(own.map(|own| (hub.key.id(), own)));
        let has_asked = |id: MachineId, key: &str| asked.get(&id).is_some_and(|a| a.0 == key);
        self.signed.retain(|one| has_asked(one.machine, &one.key));
        let is_signed = |id: &MachineId| self.signed.iter().any(|one| one.machine == *id);
        self.given.retain(|_, times| {
            times.retain(|at| at.elapsed() < DAY);
            !times.is_empty()
        });
        let may = |id: &MachineId| self.given.get(id).is_none_or(|t| t.len() < MAX_A_DAY);
        asked.retain(|id, _| !is_signed(id) && may(id));
        if asked.is_empty() {
            self.waiting = None;
            return Ok(None);
        }
        let before = self.waiting.take();
        let first = before.as_ref().map_or_else(Instant::now, |b| b.first);
        let same = before.filter(|before| before.asked == asked);
        let since = same.map_or_else(Instant::now, |before| before.since);
        let settled = match is_late {
            true => LONGEST,
            false => SETTLE.saturating_sub(since.elapsed()),
        };
        let left = settled.min(LONGEST.saturating_sub(first.elapsed()));
        if !left.is_zero() {
            self.waiting = Some(Waiting {
                asked,
                since,
                first,
            });
            return Ok(Some(left));
        }
        self.sign(asked, names(&hub.network).await)?;
        Ok(None)
    }

    fn sign(
        &mut self,
        asked: BTreeMap<MachineId, Asked>,
        names: Option<Status>,
    ) -> Result<(), DaemonError> {
        let one = |(key, address): &Asked| {
            let name = names.as_ref().and_then(|names| name_at(names, *address));
            (public(key).unwrap_or_default(), Place::new(*address, name))
        };
        let wanted: Vec<_> = asked.values().map(one).collect();
        let issued = block_in_place(|| issue(&wanted))?;
        let Issued {
            authority,
            certificates,
            until,
        } = issued;
        let authority = PageAuthority {
            certificate: STANDARD.encode(authority),
            until: until * 1000,
        };
        for ((machine, (key, _)), certificate) in asked.into_iter().zip(certificates) {
            self.given.entry(machine).or_default().push(Instant::now());
            self.signed.push(SignedFor {
                machine,
                key,
                certificate: STANDARD.encode(certificate),
                authority: authority.clone(),
            });
        }
        Ok(())
    }
}

/// The Human's other machines that ask, are connected, and can serve the page. And whether
/// one of them has no authority and did not ask yet, as it has not heard that it should.
fn others(hub: &Hub) -> Result<(BTreeMap<MachineId, Asked>, bool), DaemonError> {
    let links: Vec<_> = lock(&hub.links)
        .iter()
        .filter(|(_, link)| link.greeted)
        .map(|(id, link)| (*id, link.peer.connection.remote_address().ip()))
        .collect();
    hub.with(|active| {
        let engine = &active.engine;
        let own = links
            .into_iter()
            .filter(|(id, _)| may_share(hub, engine, *id));
        let mut is_late = false;
        let asks = |(id, from): (MachineId, IpAddr)| {
            let facts = hub.fleet.of(id)?.roles.filter(|facts| facts.able)?;
            let says = address_of(facts.page_url.as_deref()?)?.ip();
            let trust = facts.trust.unwrap_or_default();
            is_late |= trust.asks.is_none() && trust.authorities.is_empty();
            let key = trust.asks?;
            let from = from.to_canonical();
            (says == from && public(&key).is_some()).then_some((id, (key, from)))
        };
        let asked = own.filter_map(asks).collect();
        Ok::<_, DaemonError>((asked, is_late))
    })
}

fn public(key: &str) -> Option<Vec<u8>> {
    // Longer than any key of this kind.
    let key = Some(key).filter(|key| key.len() < 100)?;
    let key = STANDARD.decode(key).ok()?;
    is_public_key(&key).then_some(key)
}

/// Without names, phones open the page by its address, as murmur's own links do.
pub(super) async fn names(network: &Network) -> Option<Status> {
    match network {
        Network::Tailnet { client, .. } => client.status().await.ok(),
        Network::Fixed(_) | Network::FixedNet(..) | Network::Near(..) => None,
    }
}

fn name_at(names: &Status, address: IpAddr) -> Option<&str> {
    let mut nodes = [&names.this].into_iter().chain(&names.peers);
    let node = nodes.find(|node| node.addresses.contains(&address))?;
    let name = node.dns_name.as_deref()?;
    // The others refuse an authority for a name outside their network.
    is_near(name, names.this.dns_name.as_deref()?).then_some(name)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn node(name: Option<&str>, address: &str) -> murmur_tailnet::Node {
        let node = serde_json::json!({
            "HostName": "x", "DNSName": name.unwrap_or_default(), "UserID": 1,
            "TailscaleIPs": [address],
        });
        serde_json::from_value(node).unwrap()
    }

    #[test]
    fn a_name_is_what_tailscale_here_knows_for_the_address() {
        let names = Status {
            this: node(Some("desk.tail1.ts.net."), "100.64.0.1"),
            peers: vec![
                node(Some("laptop.tail1.ts.net."), "100.64.0.2"),
                node(Some("www.bank.example."), "100.64.0.3"),
                node(None, "100.64.0.4"),
            ],
            tailnet: String::new(),
            users: std::collections::HashMap::new(),
        };
        for (address, name) in [
            ("100.64.0.1", Some("desk.tail1.ts.net")),
            ("100.64.0.2", Some("laptop.tail1.ts.net")),
            ("100.64.0.3", None),
            ("100.64.0.4", None),
            ("100.64.0.5", None),
        ] {
            let found = name_at(&names, address.parse().unwrap());
            assert_eq!(found, name, "{address}");
        }
    }
}
