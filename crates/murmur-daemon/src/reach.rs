//! Whether a phone of the Human can open the page now.
//!
//! A phone outside the tailnet gets no byte from the page, so no page can tell it
//! why. This machine can: its Tailscale client knows which phones are connected.
//! It asks only while a screen looks, and tells only its own screens.

use std::{
    io::ErrorKind,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use murmur_proto::{Activity, NearPhone, PageReach, PhoneState, PhoneSystem, Reach, Status, Visit};
use murmur_tailnet::Node;
use tokio::{
    net::TcpStream,
    runtime::Handle,
    time::{sleep, timeout},
};

use crate::{
    Network,
    hub::{Hub, lock, now},
};

/// A screen that waits for a phone asks again about this often.
const FRESH_MILLIS: u64 = 3_000;
/// A machine in the tailnet answers in less, and a firewall that drops never does.
const PAGE_WAIT: Duration = Duration::from_secs(3);

#[derive(Default)]
pub(crate) struct Cache {
    found: Mutex<Option<Found>>,
    /// When the tailnet was last asked.
    asked: AtomicU64,
    /// Where the page is, if not here, as the last status said.
    elsewhere: Mutex<Option<String>>,
    /// Until when somebody waits for a phone, and whether a task looks for them.
    watched: AtomicU64,
    is_watching: AtomicBool,
}

#[derive(Clone, PartialEq, Eq)]
struct Found {
    /// With the addresses of each, to know its visits.
    phones: Option<Vec<(NearPhone, Vec<IpAddr>)>>,
    page: Option<PageReach>,
}

/// What is known, for a status that is complete otherwise. Looks again in the
/// background if that is old, and tells the screens if it changed.
pub(crate) fn read(hub: &Arc<Hub>, status: &Status) -> Option<Reach> {
    let cache = &hub.web.reach;
    let elsewhere = match &status.web {
        Some(_) => None,
        None => Some(status.roles.page_url.clone()?),
    };
    if matches!(hub.network, Network::Fixed(_) | Network::Near(..)) {
        return None;
    }
    *lock(&cache.elsewhere) = elsewhere;
    if let (true, Ok(runtime)) = (cache.is_due(), Handle::try_current()) {
        runtime.spawn(look(hub.clone()));
    }
    let found = lock(&cache.found).clone()?;
    let is_here = status.web.is_some();
    let phones = found.phones.map(|phones| {
        let seen = |(phone, addresses): (NearPhone, Vec<IpAddr>)| {
            visited(phone, &addresses, &status.visits, is_here)
        };
        phones.into_iter().map(seen).collect()
    });
    Some(Reach {
        phones,
        // The page may have come here meanwhile.
        page: found.page.filter(|_| !is_here),
        at: cache.asked.load(Ordering::Relaxed),
    })
}

/// Somebody waits for a phone until then, for example with a pairing code. The
/// screens learn of each change meanwhile, without asking.
pub(crate) fn watch(hub: &Arc<Hub>, until: u64) {
    let cache = &hub.web.reach;
    cache.watched.fetch_max(until, Ordering::Relaxed);
    let (Ok(runtime), false) = (
        Handle::try_current(),
        cache.is_watching.swap(true, Ordering::Relaxed),
    ) else {
        return;
    };
    let hub = hub.clone();
    runtime.spawn(async move {
        while now() < hub.web.reach.watched.load(Ordering::Relaxed) {
            if hub.web.reach.is_due() {
                look(hub.clone()).await;
            }
            sleep(Duration::from_millis(FRESH_MILLIS)).await;
        }
        hub.web.reach.is_watching.store(false, Ordering::Relaxed);
    });
}

impl Cache {
    /// Whether what is known is old. Only one caller gets a yes.
    fn is_due(&self) -> bool {
        let (at, asked) = (now(), self.asked.load(Ordering::Relaxed));
        let (set, keep) = (Ordering::Relaxed, Ordering::Relaxed);
        at.saturating_sub(asked) >= FRESH_MILLIS
            && self.asked.compare_exchange(asked, at, set, keep).is_ok()
    }
}

async fn look(hub: Arc<Hub>) {
    let client = match &hub.network {
        Network::Tailnet { client, .. } | Network::FixedNet(_, client) => client.clone(),
        Network::Fixed(_) | Network::Near(..) => return,
    };
    let tailnet = client.status().await.ok();
    let phones = tailnet.and_then(|tailnet| phones(&tailnet));
    let elsewhere = lock(&hub.web.reach.elsewhere).clone();
    // The answer of a page behind a firewall takes seconds, so this is told first.
    let before = lock(&hub.web.reach.found)
        .as_ref()
        .and_then(|found| found.page);
    let page = before.filter(|_| elsewhere.is_some());
    tell(
        &hub,
        Found {
            phones: phones.clone(),
            page,
        },
    );
    if let Some(address) = elsewhere.as_deref().and_then(address) {
        let page = Some(knock(address).await);
        tell(&hub, Found { phones, page });
    }
}

fn tell(hub: &Hub, found: Found) {
    let mut known = lock(&hub.web.reach.found);
    if known.as_ref() != Some(&found) {
        *known = Some(found);
        drop(known);
        hub.tell(Activity::StatusChanged);
    }
}

/// The Human's own phones and tablets. `None` if the tailnet does not say whose a
/// device is: a tagged machine has no user, and some servers name no system.
fn phones(tailnet: &murmur_tailnet::Status) -> Option<Vec<(NearPhone, Vec<IpAddr>)>> {
    let own = &tailnet.this;
    let says_systems = tailnet.peers.iter().any(|peer| !peer.os.is_empty());
    if !own.tags.is_empty() || (!tailnet.peers.is_empty() && !says_systems) {
        return None;
    }
    let mine = tailnet
        .peers
        .iter()
        .filter(|peer| peer.owner == own.owner && peer.tags.is_empty());
    let mut phones: Vec<_> = mine.filter_map(phone).collect();
    // The same order each time, so that nothing jumps on a screen.
    phones.sort_by(|a, b| a.0.name.cmp(&b.0.name));
    Some(phones)
}

fn phone(node: &Node) -> Option<(NearPhone, Vec<IpAddr>)> {
    let system = match node.os.as_str() {
        "iOS" => PhoneSystem::Ios,
        "android" => PhoneSystem::Android,
        _ => return None,
    };
    // Phones often report "localhost" as their hostname.
    let first = node
        .dns_name
        .as_deref()
        .and_then(|name| name.split('.').next());
    let phone = NearPhone {
        name: first.unwrap_or(&node.hostname).to_owned(),
        system,
        state: match node.online {
            true => PhoneState::Connected,
            false => PhoneState::Away,
        },
        since: node.last_seen.filter(|_| !node.online),
    };
    Some((phone, node.addresses.clone()))
}

/// Only the machine with the page knows who opened it.
fn visited(
    mut phone: NearPhone,
    addresses: &[IpAddr],
    visits: &[Visit],
    is_here: bool,
) -> NearPhone {
    if phone.state == PhoneState::Away || !is_here {
        return phone;
    }
    let visit = visits
        .iter()
        .find(|visit| addresses.contains(&visit.address));
    (phone.state, phone.since) = match visit {
        Some(visit) => (PhoneState::Opened, Some(visit.at)),
        None => (PhoneState::Idle, None),
    };
    phone
}

/// `http://100.64.0.1:47801/` as an address. A name is not looked up: murmur
/// writes numbers.
fn address(url: &str) -> Option<SocketAddr> {
    let host = url.strip_prefix("http://")?;
    host.trim_end_matches('/').parse().ok()
}

/// Goes the way a phone goes, as far as a machine can: over the tailnet to the
/// port of the page. Asks for nothing, so it is no visit.
async fn knock(address: SocketAddr) -> PageReach {
    match timeout(PAGE_WAIT, TcpStream::connect(address)).await {
        Ok(Ok(_)) => PageReach::Answers,
        Ok(Err(error)) if error.kind() == ErrorKind::ConnectionRefused => PageReach::Closed,
        // No way there is no answer either.
        Ok(Err(_)) | Err(_) => PageReach::Silent,
    }
}

#[cfg(test)]
#[path = "reach_tests.rs"]
mod tests;
