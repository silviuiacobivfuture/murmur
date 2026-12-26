//! Turns the web page on and off, and remembers its paired phones.

use std::{net::Ipv4Addr, sync::Arc, time::Duration};

use murmur_proto::{Activity, Reply, Secret, Visit};
use murmur_web::{Config, Phone, PhoneStore, Phones, Server, WebError};
use tokio::{
    sync::{Mutex, broadcast},
    task::block_in_place,
};

use crate::{
    DaemonError, Network,
    guard::stored_pin,
    house::House,
    hub::{Active, Hub, lock},
    profile::{DOWNLOADS, PAGE, PHONES, Profile, random},
};

pub(crate) const PORT: u16 = 47_801;
/// The tailnet can come up after the daemon does.
const RETRY: Duration = Duration::from_secs(10);

pub(crate) struct Web {
    phones: Arc<Phones>,
    server: Mutex<Option<Server>>,
    address: std::sync::Mutex<Option<String>>,
    /// Marks requests from the page. Pairing a phone needed the PIN, so its
    /// requests do not. Never stored, and the page cannot be made to reveal it.
    pass: Secret,
}

impl Web {
    pub(crate) fn open(
        profile: &Profile,
        activity: broadcast::Sender<Activity>,
    ) -> Result<Self, DaemonError> {
        let store = Stored(profile.clone(), activity);
        let pass = random::<32>()?.map(|byte| format!("{byte:02x}")).concat();
        Ok(Self {
            phones: Phones::open(Box::new(store))?,
            server: Mutex::default(),
            address: std::sync::Mutex::default(),
            pass: Secret(pass),
        })
    }

    /// Compares all of it whatever the first difference is.
    pub(crate) fn issued(&self, pass: &Secret) -> bool {
        let (ours, given) = (self.pass.0.as_bytes(), pass.0.as_bytes());
        let differences = ours.iter().zip(given).fold(0, |all, (a, b)| all | (a ^ b));
        ours.len() == given.len() && differences == 0
    }

    pub(crate) fn address(&self) -> Option<String> {
        lock(&self.address).clone()
    }

    /// Empty while the page is being turned on or off.
    pub(crate) fn visits(&self) -> Vec<Visit> {
        let server = self.server.try_lock();
        server.map_or_else(
            |_| Vec::new(),
            |server| server.as_ref().map_or_else(Vec::new, Server::visits),
        )
    }

    pub(crate) fn phones(&self) -> Vec<murmur_core::Label> {
        self.phones.list().into_iter().map(|p| p.name).collect()
    }
}

struct Stored(Profile, broadcast::Sender<Activity>);

impl PhoneStore for Stored {
    fn load(&self) -> Result<Vec<Phone>, String> {
        let phones = self.0.load(PHONES).map_err(|error| error.to_string())?;
        Ok(phones.unwrap_or_default())
    }

    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        let saved = self.0.save(PHONES, &phones);
        let _ = self.1.send(Activity::StatusChanged);
        saved.map_err(|error| error.to_string())
    }

    fn visited(&self) {
        let _ = self.1.send(Activity::StatusChanged);
    }
}

async fn start(hub: &Hub) -> Result<(), DaemonError> {
    let mut server = hub.web.server.lock().await;
    if server.is_some() {
        return Ok(());
    }
    let (listen, names) = match &hub.network {
        Network::Tailnet { client, .. } => {
            let this = client.status().await?.this;
            let ip = this.addresses.iter().find(|ip| ip.is_ipv4());
            let ip = *ip.ok_or(WebError::AddressMissing)?;
            ((ip, PORT).into(), this.dns_name.into_iter().collect())
        }
        Network::Fixed(_) | Network::FixedNet(..) => ((Ipv4Addr::LOCALHOST, 0).into(), Vec::new()),
    };
    let config = Config {
        listen,
        names,
        daemon: hub.socket.clone(),
        downloads: hub.profile.path(DOWNLOADS),
        pass: Some(hub.web.pass.clone()),
    };
    let started = Server::start(config, hub.web.phones.clone()).await?;
    *lock(&hub.web.address) = Some(started.url());
    *server = Some(started);
    drop(server);
    hub.changed();
    Ok(())
}

pub(crate) async fn stop(hub: &Hub) {
    let server = hub.web.server.lock().await.take();
    *lock(&hub.web.address) = None;
    if let Some(server) = server {
        server.stop().await;
    }
}

/// Starts the page if it was on before, as soon as that is possible.
pub(crate) async fn resume(hub: Arc<Hub>) {
    let mut reported = false;
    while matches!(hub.profile.load(PAGE), Ok(Some(true))) {
        match start(&hub).await {
            Ok(()) => return,
            Err(error) if !reported => {
                hub.problem(&error);
                reported = true;
            }
            Err(_) => {}
        }
        tokio::time::sleep(RETRY).await;
    }
}

/// The page and its phones are kept with the first session, whose PIN protects
/// them. Otherwise a session without one would be a way around it.
pub(crate) fn home(house: &House, hub: &Hub) -> Result<Arc<Hub>, DaemonError> {
    if !hub.has_session() {
        return Err(DaemonError::NoSession);
    }
    let home = house.first().hub.clone();
    let is_locked =
        |active: &mut Active| Ok::<_, DaemonError>(stored_pin(&active.engine)?.1.is_some());
    if !std::ptr::eq(Arc::as_ptr(&home), hub) && home.has_session() && home.with(is_locked)? {
        let (_, name) = home.session().ok_or(DaemonError::NoSession)?;
        return Err(DaemonError::PageElsewhere(name));
    }
    Ok(home)
}

pub(crate) async fn set(hub: &Hub, enabled: bool) -> Result<(), DaemonError> {
    if enabled {
        start(hub).await?;
    } else {
        stop(hub).await;
        hub.changed();
    }
    block_in_place(|| hub.profile.save(PAGE, &enabled))
}

pub(crate) async fn pair(hub: &Hub) -> Result<Reply, DaemonError> {
    let server = hub.web.server.lock().await;
    let server = server.as_ref().ok_or(DaemonError::PageOff)?;
    let code = server.pair_phone()?;
    Ok(Reply::PairCode {
        url: code.url,
        expires: code.expires,
    })
}

pub(crate) fn revoke(hub: &Hub, phone: &murmur_core::Label) -> Result<(), DaemonError> {
    let result = block_in_place(|| hub.web.phones.revoke(phone));
    hub.changed();
    Ok(result?)
}
