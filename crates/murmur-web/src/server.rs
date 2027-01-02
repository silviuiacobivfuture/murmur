//! Listens on the tailnet address and serves each connection.

use std::{
    convert::Infallible,
    io::ErrorKind,
    net::{IpAddr, SocketAddr},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use hyper::{Request, body::Incoming, server::conn::http1, service::service_fn};
use hyper_util::rt::{TokioIo, TokioTimer};
use murmur_proto::{Secret, Visit};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    task::{JoinHandle, JoinSet},
};

use crate::{
    Https, Phones, WebError,
    codes::Codes,
    daemon::Daemon,
    download::Downloads,
    gate::Gate,
    https::{Scheme, scheme_of},
    hubs::Hubs,
    limits::{Attempts, Connections},
    media::Media,
    owner::Owners,
    passes::Book,
    respond::Response,
    routes::Context,
    signature::Signatures,
    signpost::Post,
    upload::Uploads,
    view::Views,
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
    /// Unlocks the daemon's protected actions, since the Human paired each phone.
    pub pass: Option<Secret>,
    /// The phones of the Human's other machines. Without it none of them get in.
    pub book: Option<Arc<dyn Book>>,
    /// Turns https on beside http, once it has a certificate.
    pub https: Https,
}

/// A link that pairs one phone, to be shown as a QR code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairCode {
    /// Holds a secret: show it to the Human, and never log it.
    pub url: String,
    /// Unix milliseconds.
    pub expires: u64,
}

/// The running web page. Dropping it closes every connection.
pub struct Server {
    pub(crate) address: SocketAddr,
    pub(crate) site: Site,
    pub(crate) tasks: Vec<JoinHandle<()>>,
}

/// What is behind the address.
#[derive(Clone)]
pub(crate) enum Site {
    /// The page with the rooms.
    Page(Arc<Context>),
    /// Only where the page is now.
    Post(Arc<Post>),
}

impl Site {
    fn seen(&self) -> (&Visits, &Phones) {
        match self {
            Self::Page(context) => (&context.visits, &context.phones),
            Self::Post(post) => (&post.visits, &post.phones),
        }
    }

    async fn answer(&self, from: IpAddr, request: Request<Incoming>) -> Response {
        match self {
            Self::Page(context) => context.answer(from, request).await,
            Self::Post(post) => post.answer(from, request).await,
        }
    }
}

impl Server {
    /// Starts serving. Must be called in a tokio runtime.
    pub async fn start(config: Config, phones: Arc<Phones>) -> Result<Self, WebError> {
        let (listener, address) = bind(config.listen).await?;
        let daemon = Daemon {
            socket: config.daemon,
            pass: config.pass,
            room: None,
            open: None,
        };
        let context = Arc::new(Context {
            gate: Gate::new(address, &config.names),
            phones,
            book: config.book,
            codes: Codes::default(),
            signatures: Signatures::default(),
            attempts: Attempts::default(),
            visits: Visits::default(),
            hubs: Hubs::start(daemon.clone()),
            downloads: Downloads::open(config.downloads.clone())?,
            uploads: Uploads::open(config.downloads)?,
            owners: Owners::default(),
            views: Views::default(),
            media: Media::default(),
            daemon,
        });
        let tasks = vec![
            tokio::spawn(accept(listener, Site::Page(context.clone()), config.https)),
            tokio::spawn(clean(context.clone())),
        ];
        Ok(Self {
            address,
            site: Site::Page(context),
            tasks,
        })
    }

    /// Where the page could be served now. It differs only in an open port.
    pub async fn can_start(listen: SocketAddr) -> Result<SocketAddr, WebError> {
        bind(listen).await.map(|(_, address)| address)
    }

    pub fn port(&self) -> u16 {
        self.address.port()
    }

    /// The page's address, without a pairing code.
    pub fn url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// Makes a code that pairs one phone within 5 minutes. It replaces any
    /// earlier code.
    pub fn pair_phone(&self) -> Result<PairCode, WebError> {
        let context = match &self.site {
            Site::Page(context) => context,
            Site::Post(post) => return Err(WebError::Moved(post.to().machine)),
        };
        let (code, expires) = context.codes.issue()?;
        // Browsers never send the part after '#', so it cannot be logged.
        Ok(PairCode {
            url: format!("{}#pair={code}", self.url()),
            expires,
        })
    }

    /// Other devices that got here, paired or not.
    pub fn visits(&self) -> Vec<Visit> {
        let own = self.address.ip().to_canonical();
        let mut visits = self.site.seen().0.list();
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

pub(crate) async fn bind(listen: SocketAddr) -> Result<(TcpListener, SocketAddr), WebError> {
    if is_open(listen.ip()) {
        return Err(WebError::OpenAddress);
    }
    let listener = TcpListener::bind(listen)
        .await
        .map_err(|error| match error.kind() {
            ErrorKind::AddrInUse => WebError::AddressInUse,
            ErrorKind::AddrNotAvailable => WebError::AddressMissing,
            _ => WebError::Io(error.to_string()),
        })?;
    let address = listener
        .local_addr()
        .map_err(|error| WebError::Io(error.to_string()))?;
    Ok((listener, address))
}

fn is_open(ip: IpAddr) -> bool {
    let ip = ip.to_canonical();
    ip.is_unspecified() || ip.is_multicast()
}

async fn clean(context: Arc<Context>) {
    loop {
        tokio::time::sleep(CLEAN_EVERY).await;
        context.uploads.clean();
        context.media.clean();
        context.owners.unlocked.clean();
        context.owners.logs.clean();
    }
}

pub(crate) async fn accept(listener: TcpListener, site: Site, https: Https) {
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
        let (visits, phones) = site.seen();
        if visits.note(from) {
            phones.visited();
        }
        if let Some(slot) = connections.open(from) {
            let (site, https) = (site.clone(), https.clone());
            open.spawn(async move {
                receive(stream, from, site, https).await;
                drop(slot);
            });
        }
    }
}

/// Whatever this takes, it counts as an open connection of that device.
async fn receive(stream: TcpStream, from: IpAddr, site: Site, https: Https) {
    // Small live updates must not wait to be combined.
    let _ = stream.set_nodelay(true);
    match scheme_of(&stream, HEADER_PATIENCE).await {
        Some(Scheme::Http) => serve(stream, (from, Scheme::Http), site).await,
        Some(Scheme::Https) => {
            if let Some(stream) = https.accept(stream).await {
                tokio::select! {
                    () = serve(stream, (from, Scheme::Https), site) => {}
                    () = https.turned_off() => {}
                }
            }
        }
        None => {}
    }
}

async fn serve<S>(stream: S, (from, scheme): (IpAddr, Scheme), site: Site)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let service = service_fn(|mut request| {
        let site = site.clone();
        request.extensions_mut().insert(scheme);
        async move { Ok::<_, Infallible>(site.answer(from, request).await) }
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
