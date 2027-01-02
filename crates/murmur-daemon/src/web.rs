//! The web page of this machine, or the signpost in its place, and the devices that are
//! signed in. `page` decides which of them is shown.

mod room;

use std::{
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, OnceLock, Weak},
    time::Duration,
};

use murmur_core::Label;
use murmur_proto::{Activity, PhoneId, Secret, Visit};
use murmur_web::{Config, Https, Phone, PhoneStore, Phones, Server, Signpost, WebError};
use tokio::{
    net::TcpSocket,
    sync::Mutex,
    time::{Instant, sleep},
};

use crate::{
    DaemonError, Network,
    fleet::Fleet,
    guard::stored_pin,
    hub::{Active, Hub, lock},
    phones,
    profile::{DOWNLOADS, PHONES, Profile, random},
    reach,
};

pub(crate) use self::room::{Kept, claim, home, room};

pub(crate) const PORT: u16 = 47_801;
/// How long the page waits for its port before it takes another one.
const PORT_FREE: Duration = Duration::from_secs(1);
const PORT_PAUSE: Duration = Duration::from_millis(50);

pub(crate) struct Web {
    pub(crate) phones: Arc<Phones>,
    pub(crate) given: phones::Given,
    /// Whose page this is.
    pub(crate) hub: Arc<OnceLock<Weak<Hub>>>,
    /// What this machine knows of the Human's phones in the tailnet.
    pub(crate) reach: reach::Cache,
    /// `trust` gives it a certificate.
    pub(crate) https: Https,
    server: Mutex<Option<Running>>,
    /// Where the page is, if it is shown here.
    address: std::sync::Mutex<Option<String>>,
    port: std::sync::Mutex<Arc<Port>>,
    /// Marks requests from the page. Its devices signed in with the password of murmur, so
    /// their requests need no PIN. Never stored, and the page cannot be made to reveal it.
    pass: Secret,
}

/// Tests leave the port open. A signpost must be where the page was, and so must the page
/// after this machine went to another group.
#[derive(Default)]
struct Port {
    number: std::sync::Mutex<u16>,
    held: std::sync::Mutex<Option<TcpSocket>>,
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
    pub(crate) fn open(profile: &Profile, fleet: Arc<Fleet>) -> Result<Self, DaemonError> {
        let store = Stored(profile.clone(), fleet);
        let pass = random::<32>()?.map(|byte| format!("{byte:02x}")).concat();
        Ok(Self {
            phones: Phones::open(Box::new(store))?,
            given: phones::Given::default(),
            hub: Arc::default(),
            reach: reach::Cache::default(),
            https: Https::default(),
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

    /// Takes over the devices of another room or group. Their cookies go on.
    pub(crate) fn adopt(&self, other: &Self) -> Result<(), DaemonError> {
        let port = lock(&other.port).clone();
        *lock(&self.port) = port;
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

struct Stored(Profile, Arc<Fleet>);

impl Stored {
    /// On the screens of all rooms, since the page belongs to none of them.
    fn tell(&self) {
        if let Some(house) = self.1.house() {
            house.tell_all(&Activity::StatusChanged);
        }
    }
}

impl PhoneStore for Stored {
    fn load(&self) -> Result<Vec<Phone>, String> {
        let phones = self.0.load(PHONES).map_err(|error| error.to_string())?;
        Ok(phones.unwrap_or_default())
    }

    fn save(&self, phones: &[Phone]) -> Result<(), String> {
        let saved = self.0.save(PHONES, &phones);
        self.tell();
        // `phones::run` tells the other machines.
        self.1.changes.send_modify(|count| *count += 1);
        saved.map_err(|error| error.to_string())
    }

    fn visited(&self) {
        self.tell();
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
        Network::Fixed(_) | Network::FixedNet(..) | Network::Near(..) => {
            let port = *lock(&lock(&hub.web.port).number);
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
            https: web.https.clone(),
        };
        let paired = web.phones.clone();
        let port = lock(&web.port).clone();
        drop(lock(&port.held).take());
        let started = match what {
            Show::Signpost(to) => Server::start_signpost(config, paired, to).await,
            _ => match start_soon(&config, &paired).await {
                // Any port will do, and another program took the one of before.
                Err(WebError::AddressInUse) if !matches!(hub.network, Network::Tailnet { .. }) => {
                    let listen = (Ipv4Addr::LOCALHOST, 0).into();
                    Server::start(Config { listen, ..config }, paired).await
                }
                started => started,
            },
        };
        // A signpost is of use only where the page was, so it tries the same port again.
        let started = started.inspect_err(|_| {
            if is_page {
                *lock(&port.number) = 0;
            }
        })?;
        *lock(&port.number) = started.port();
        *lock(&web.address) = is_page.then(|| started.url());
        *server = Some(Running {
            server: started,
            is_page,
        });
        hub.changed();
    }
    Ok(())
}

/// The others were told of this address, so what holds it only for a moment does not
/// change it.
async fn start_soon(config: &Config, paired: &Arc<Phones>) -> Result<Server, WebError> {
    let until = Instant::now() + PORT_FREE;
    loop {
        match Server::start(config.clone(), paired.clone()).await {
            Err(WebError::AddressInUse) if Instant::now() < until => sleep(PORT_PAUSE).await,
            started => return started,
        }
    }
}

pub(crate) async fn stop(hub: &Hub) {
    // Stopping cannot fail.
    let _ = show(hub, Show::Nothing).await;
}

/// Keeps an open port until the page starts there. Without that another program can get it
/// after the others were told of it. Nobody can connect to it.
fn hold(port: &Port, listen: SocketAddr) -> Result<SocketAddr, DaemonError> {
    let mut held = lock(&port.held);
    let failed = |error: std::io::Error| WebError::Io(error.to_string());
    let socket = match held.take() {
        Some(socket) => socket,
        None => {
            let socket = TcpSocket::new_v4().map_err(failed)?;
            socket.set_reuseaddr(!cfg!(windows)).map_err(failed)?;
            socket.bind(listen).map_err(failed)?;
            socket
        }
    };
    let address = socket.local_addr().map_err(failed)?;
    *held = Some(socket);
    Ok(address)
}

/// The address the page has here, or would have. Fails if it could not start.
pub(crate) async fn try_out(hub: &Hub) -> Result<Option<String>, DaemonError> {
    if let Some(running) = &*hub.web.server.lock().await {
        return Ok(Some(running.server.url()));
    }
    let (listen, _) = place(hub).await?;
    let port = lock(&hub.web.port).clone();
    let address = match &hub.network {
        Network::Tailnet { .. } => Server::can_start(listen).await?,
        _ => hold(&port, listen)?,
    };
    // Others are told of it, so it stays the same if the port was open.
    *lock(&port.number) = address.port();
    Ok(Some(format!("http://{address}/")))
}

pub(crate) fn has_pin(hub: &Hub) -> Result<bool, DaemonError> {
    hub.with(|active: &mut Active| Ok::<_, DaemonError>(stored_pin(&active.engine)?.1.is_some()))
}
