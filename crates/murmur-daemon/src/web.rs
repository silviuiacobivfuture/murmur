//! The web page of this machine, or the signpost in its place, and its paired
//! phones. `main_role` decides which of them is shown.

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, OnceLock, Weak},
};

use murmur_core::Label;
use murmur_proto::{Activity, PhoneId, Reply, Secret, Visit};
use murmur_web::{Config, Phone, PhoneStore, Phones, Server, Signpost, WebError};
use tokio::sync::{Mutex, broadcast};

use crate::{
    DaemonError, Network,
    fleet::Fleet,
    guard::stored_pin,
    house::House,
    house::Room,
    hub::{Active, Hub, lock},
    main_role, phones,
    profile::{DOWNLOADS, PHONES, Profile, random},
};

pub(crate) const PORT: u16 = 47_801;

pub(crate) struct Web {
    pub(crate) phones: Arc<Phones>,
    pub(crate) given: phones::Given,
    /// Whose page this is.
    pub(crate) hub: Arc<OnceLock<Weak<Hub>>>,
    server: Mutex<Option<Running>>,
    /// Where the page is, if it is shown here.
    address: std::sync::Mutex<Option<String>>,
    /// Tests leave the port open. A signpost must be where the page was.
    port: std::sync::Mutex<u16>,
    /// Marks requests from the page. Pairing a phone needed the PIN, so its
    /// requests do not. Never stored, and the page cannot be made to reveal it.
    pass: Secret,
}

struct Running {
    server: Server,
    /// Unless this is a signpost.
    is_page: bool,
}

/// What others find at this machine's address.
pub(crate) enum Show {
    Nothing,
    Page,
    Signpost(Signpost),
}

impl Web {
    pub(crate) fn open(
        profile: &Profile,
        activity: broadcast::Sender<Activity>,
        fleet: Arc<Fleet>,
    ) -> Result<Self, DaemonError> {
        let store = Stored(profile.clone(), activity, fleet);
        let pass = random::<32>()?.map(|byte| format!("{byte:02x}")).concat();
        Ok(Self {
            phones: Phones::open(Box::new(store))?,
            given: phones::Given::default(),
            hub: Arc::default(),
            server: Mutex::default(),
            address: std::sync::Mutex::default(),
            port: std::sync::Mutex::default(),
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
        let shown = server.as_deref().ok().and_then(Option::as_ref);
        shown.map_or_else(Vec::new, |running| running.server.visits())
    }

    pub(crate) fn phones(&self) -> Vec<Label> {
        self.phones.list().into_iter().map(|p| p.name).collect()
    }

    /// Whether a phone has a cookie of this page.
    pub(crate) fn knows(&self, phone: PhoneId) -> bool {
        let mut phones = self.phones.list().into_iter();
        phones.any(|known| known.id == Some(phone))
    }

    /// Takes over the phones of another session, unless this one has a PIN:
    /// they did not show it.
    pub(crate) fn adopt(&self, other: &Self) -> Result<(), DaemonError> {
        let phones = other.phones.list();
        if phones.is_empty() {
            return Ok(());
        }
        self.phones.adopt(phones.clone())?;
        for phone in phones {
            other.phones.revoke(&phone.name)?;
        }
        Ok(())
    }
}

struct Stored(Profile, broadcast::Sender<Activity>, Arc<Fleet>);

impl PhoneStore for Stored {
    fn load(&self) -> Result<Vec<Phone>, String> {
        let phones = self.0.load(PHONES).map_err(|error| error.to_string())?;
        Ok(phones.unwrap_or_default())
    }

    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        let saved = self.0.save(PHONES, &phones);
        let _ = self.1.send(Activity::StatusChanged);
        // `phones::run` tells the other machines.
        self.2.changes.send_modify(|count| *count += 1);
        saved.map_err(|error| error.to_string())
    }

    fn visited(&self) {
        let _ = self.1.send(Activity::StatusChanged);
    }
}

/// Where to listen, and by which other names the page may be opened.
async fn place(hub: &Hub) -> Result<(SocketAddr, Vec<String>), DaemonError> {
    Ok(match &hub.network {
        Network::Tailnet { client, .. } => {
            let this = client.status().await?.this;
            let ip = this.addresses.iter().find(|ip| ip.is_ipv4());
            let ip = *ip.ok_or(WebError::AddressMissing)?;
            ((ip, PORT).into(), this.dns_name.into_iter().collect())
        }
        Network::Fixed(_) | Network::FixedNet(..) => {
            let port = *lock(&hub.web.port);
            ((Ipv4Addr::LOCALHOST, port).into(), Vec::new())
        }
    })
}

/// Makes this what others find here. Does nothing if it is so already, and
/// tells screens and other machines otherwise.
pub(crate) async fn show(hub: &Hub, what: Show) -> Result<(), DaemonError> {
    let web = &hub.web;
    let mut server = web.server.lock().await;
    match (&*server, &what) {
        (None, Show::Nothing) => return Ok(()),
        (Some(running), Show::Page) if running.is_page => return Ok(()),
        (Some(running), Show::Signpost(to)) if !running.is_page => {
            running.server.point(to.clone());
            return Ok(());
        }
        _ => {}
    }
    *lock(&web.address) = None;
    if let Some(before) = server.take() {
        before.server.stop().await;
        hub.changed();
    }
    let is_page = matches!(what, Show::Page);
    if !matches!(what, Show::Nothing) {
        let (listen, names) = place(hub).await?;
        let config = Config {
            listen,
            names,
            daemon: hub.socket.clone(),
            downloads: hub.profile.path(DOWNLOADS),
            pass: Some(web.pass.clone()),
            book: Some(Arc::new(phones::Known(web.hub.clone()))),
        };
        let paired = web.phones.clone();
        let started = match what {
            Show::Signpost(to) => Server::start_signpost(config, paired, to).await,
            _ => Server::start(config, paired).await,
        };
        let started = started.inspect_err(|_| *lock(&web.port) = 0)?;
        *lock(&web.port) = started.port();
        *lock(&web.address) = is_page.then(|| started.url());
        *server = Some(Running {
            server: started,
            is_page,
        });
        hub.changed();
    }
    Ok(())
}

pub(crate) async fn stop(hub: &Hub) {
    // Stopping cannot fail.
    let _ = show(hub, Show::Nothing).await;
}

/// The address the page has here, or would have. Fails if it could not start.
pub(crate) async fn try_out(hub: &Hub) -> Result<Option<String>, DaemonError> {
    if let Some(running) = &*hub.web.server.lock().await {
        return Ok(Some(running.server.url()));
    }
    let (listen, _) = place(hub).await?;
    let address = Server::can_start(listen).await?;
    // Others are told of it, so it stays the same if the port was open.
    *lock(&hub.web.port) = address.port();
    Ok(Some(format!("http://{address}/")))
}

/// The page and its phones are kept with the session in which the Human chose
/// the main machine, whose PIN protects them. Otherwise a session without one
/// would be a way around it. If there are several, all machines take the same
/// one. Without any it is the first that there is.
pub(crate) fn room(house: &House) -> Arc<Room> {
    let chosen = house.rooms().into_iter().filter_map(|room| {
        let order = room.hub.with(|active| {
            let engine = &active.engine;
            let is_here = engine.is_member(engine.id()) && engine.main_chosen().is_some();
            let order = (engine.is_foreign_session(), active.enrolment.session);
            Ok::<_, DaemonError>(is_here.then_some(order))
        });
        Some((order.ok()??, room))
    });
    let first = chosen.min_by_key(|(order, _)| *order);
    first.map_or_else(|| house.usual(), |(_, room)| room)
}

/// The hub of that session, if whoever is in the session of `hub` may change
/// the page.
pub(crate) fn home(house: &House, hub: &Hub) -> Result<Arc<Hub>, DaemonError> {
    if !hub.has_session() {
        return Err(DaemonError::NoSession);
    }
    let home = room(house).hub.clone();
    if !std::ptr::eq(Arc::as_ptr(&home), hub) && home.has_session() && has_pin(&home)? {
        let (_, name) = home.session().ok_or(DaemonError::NoSession)?;
        return Err(DaemonError::PageElsewhere(name));
    }
    Ok(home)
}

pub(crate) fn has_pin(hub: &Hub) -> Result<bool, DaemonError> {
    hub.with(|active: &mut Active| Ok::<_, DaemonError>(stored_pin(&active.engine)?.1.is_some()))
}

pub(crate) async fn pair(house: &House, hub: &Hub) -> Result<Reply, DaemonError> {
    let home = home(house, hub)?;
    let server = home.web.server.lock().await;
    let Some(server) = server.as_ref().filter(|running| running.is_page) else {
        let made = phones::pair_there(house, &home)?;
        return made.ok_or_else(|| main_role::page_elsewhere(house));
    };
    let code = server.server.pair_phone()?;
    Ok(Reply::PairCode {
        url: code.url,
        expires: code.expires,
    })
}
