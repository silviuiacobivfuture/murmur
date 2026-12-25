//! Listens on the tailnet address and serves each connection.

use std::{
    convert::Infallible,
    io::ErrorKind,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use hyper::{server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use murmur_proto::{Secret, Visit};
use tokio::{
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

use crate::{
    Phones, WebError,
    codes::Codes,
    daemon::Daemon,
    download::Downloads,
    gate::Gate,
    hub::Hub,
    limits::{Attempts, Connections},
    owner::Owners,
    routes::Context,
    upload::Uploads,
    visits::Visits,
};

/// Also closes connections that stay idle this long.
const HEADER_PATIENCE: Duration = Duration::from_secs(30);
/// How often unsent files and unused unlocked connections are looked for.
const CLEAN_EVERY: Duration = Duration::from_secs(60);
const MAX_HEADERS: usize = 64;
const BUFFER: usize = 32 * 1024;

pub struct Config {
    /// This machine's tailnet address. A wildcard is refused.
    pub listen: SocketAddr,
    /// Other names the page may be opened by, such as the MagicDNS name.
    pub names: Vec<String>,
    /// The daemon's local socket.
    pub daemon: PathBuf,
    /// A private folder for copies of files while a phone downloads or sends them.
    pub downloads: PathBuf,
    /// Unlocks the daemon's protected actions, since the user paired each phone.
    pub pass: Option<Secret>,
}

/// A link that pairs one phone, to be shown as a QR code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairCode {
    /// Holds a secret: show it to the user, and never log it.
    pub url: String,
    /// Unix milliseconds.
    pub expires: u64,
}

/// The running mobile page. Dropping it closes every connection.
pub struct Server {
    address: SocketAddr,
    context: Arc<Context>,
    tasks: Vec<JoinHandle<()>>,
}

impl Server {
    /// Starts serving. Must be called in a tokio runtime.
    pub async fn start(config: Config, phones: Arc<Phones>) -> Result<Self, WebError> {
        if is_open(config.listen.ip()) {
            return Err(WebError::OpenAddress);
        }
        let listener =
            TcpListener::bind(config.listen)
                .await
                .map_err(|error| match error.kind() {
                    ErrorKind::AddrInUse => WebError::AddressInUse,
                    ErrorKind::AddrNotAvailable => WebError::AddressMissing,
                    _ => WebError::Io(error.to_string()),
                })?;
        let address = listener
            .local_addr()
            .map_err(|error| WebError::Io(error.to_string()))?;
        let hub = Arc::new(Hub::new());
        let context = Arc::new(Context {
            gate: Gate::new(address, &config.names),
            phones,
            codes: Codes::default(),
            attempts: Attempts::default(),
            visits: Visits::default(),
            hub: hub.clone(),
            downloads: Downloads::open(config.downloads.clone())?,
            uploads: Uploads::open(config.downloads)?,
            owners: Owners::new(config.daemon.clone()),
            daemon: Daemon {
                socket: config.daemon.clone(),
                pass: config.pass,
            },
        });
        let tasks = vec![
            tokio::spawn(async move { hub.run(config.daemon).await }),
            tokio::spawn(accept(listener, context.clone())),
            tokio::spawn(clean(context.clone())),
        ];
        Ok(Self {
            address,
            context,
            tasks,
        })
    }

    /// The page's address, without a pairing code.
    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// Makes a code that pairs one phone within 5 minutes. It replaces any
    /// earlier code.
    pub fn pair_phone(&self) -> Result<PairCode, WebError> {
        let (code, expires) = self.context.codes.issue()?;
        // Browsers never send the part after '#', so it cannot be logged.
        Ok(PairCode {
            url: format!("{}#pair={code}", self.url()),
            expires,
        })
    }

    /// Other devices that got here, paired or not.
    pub fn visits(&self) -> Vec<Visit> {
        let own = self.address.ip().to_canonical();
        let mut visits = self.context.visits.list();
        visits.retain(|visit| visit.address != own);
        visits
    }

    /// Closes every connection and waits until the port is free again.
    pub async fn stop(mut self) {
        for task in self.tasks.drain(..) {
            task.abort();
            // An aborted task always ends with an error.
            let _ = task.await;
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

fn is_open(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    ip.is_unspecified() || ip.is_multicast()
}

async fn clean(context: Arc<Context>) {
    loop {
        tokio::time::sleep(CLEAN_EVERY).await;
        context.uploads.clean();
        context.owners.clean();
    }
}

async fn accept(listener: TcpListener, context: Arc<Context>) {
    let connections = Connections::default();
    let mut open = JoinSet::new();
    loop {
        let accepted = tokio::select! {
            accepted = listener.accept() => accepted,
            Some(_) = open.join_next() => continue,
        };
        let Ok((stream, from)) = accepted else {
            // Usually too many open files, which passes.
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let from = from.ip().to_canonical();
        if context.visits.note(from) {
            context.phones.visited();
        }
        if let Some(slot) = connections.open(from) {
            let context = context.clone();
            open.spawn(async move {
                serve(stream, from, context).await;
                drop(slot);
            });
        }
    }
}

async fn serve(stream: TcpStream, from: IpAddr, context: Arc<Context>) {
    // Small live updates must not wait to be combined.
    let _ = stream.set_nodelay(true);
    let service = service_fn(|request| {
        let context = context.clone();
        async move { Ok::<_, Infallible>(context.answer(from, request).await) }
    });
    // Errors here are phones that went away, or senders of invalid HTTP.
    let _ = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(HEADER_PATIENCE)
        .max_headers(MAX_HEADERS)
        .max_buf_size(BUFFER)
        .serve_connection(TokioIo::new(stream), service)
        .await;
}
