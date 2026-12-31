//! The pages of the trial, on three ports: how to begin, the app itself, and one
//! that every phone has to refuse.

use std::{
    collections::{HashMap, HashSet},
    convert::Infallible,
    net::{IpAddr, SocketAddr},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use getrandom::fill;
use http_body_util::{BodyExt, Limited};
use hyper::{
    HeaderMap, Method, Request, StatusCode, body::Incoming, header, server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::{TcpListener, TcpStream},
    sync::mpsc::UnboundedSender,
    time::timeout,
};
use tokio_rustls::TlsAcceptor;

use crate::{
    Fallible,
    answer::{Answer, device, field, is_id, page, plain, png, script, with},
    certificates::Signed,
    push::{Subscription, is_push_service, public_key},
    record::{Found, Record, printable},
};

const PATIENCE: Duration = Duration::from_secs(15);
const MAX_BODY: usize = 8 * 1024;
const MOST_CODES: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Port {
    Start,
    App,
    /// Its certificate names an address that the authority must not sign for.
    Outside,
}

pub struct Site {
    address: SocketAddr,
    record: Arc<Record>,
    key: String,
    off: AtomicBool,
    /// Codes that no app has used yet, with the phone that got each.
    codes: Mutex<HashMap<String, String>>,
    /// Who tried the port that has to be refused.
    tried: Mutex<HashSet<IpAddr>>,
    /// What was printed about connections, to print it once.
    said: Mutex<HashSet<String>>,
    subscribed: UnboundedSender<()>,
}

/// What a page sends.
#[derive(Deserialize)]
struct Said {
    who: String,
    #[serde(default)]
    app: bool,
    what: Option<String>,
    found: Option<Found>,
    subscription: Option<Subscription>,
    code: Option<String>,
}

fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Site {
    /// Listens on `port` and the two after it.
    pub async fn start(
        address: IpAddr,
        port: u16,
        record: Arc<Record>,
        subscribed: UnboundedSender<()>,
    ) -> Fallible<Arc<Self>> {
        let trial = &record.trial;
        let key = public_key(&STANDARD.decode(&trial.push_key)?)?;
        let (inside, outside) = (acceptor(&trial.inside)?, acceptor(&trial.outside)?);
        let site = Arc::new(Self {
            address: SocketAddr::new(address, port),
            record,
            key,
            off: AtomicBool::new(false),
            codes: Mutex::default(),
            tried: Mutex::default(),
            said: Mutex::default(),
            subscribed,
        });
        let ports = [
            (Port::Start, None),
            (Port::App, Some(inside)),
            (Port::Outside, Some(outside)),
        ];
        for (kind, tls) in ports {
            let at = SocketAddr::new(address, site.number(kind));
            let listener = TcpListener::bind(at).await;
            let listener = listener.map_err(|error| format!("cannot use {at}: {error}"))?;
            tokio::spawn(accept(listener, site.clone(), kind, tls));
        }
        Ok(site)
    }

    pub fn start_url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// While off, every connection is closed at once.
    pub fn set_off(&self, off: bool) {
        self.off.store(off, Ordering::Relaxed);
    }

    fn number(&self, port: Port) -> u16 {
        self.address.port() + port as u16
    }

    fn say_once(&self, text: String) {
        if held(&self.said).len() < 1000 && held(&self.said).insert(text.clone()) {
            println!("{text}");
        }
    }

    /// The host of the request without its port, if it means this machine. Others
    /// could use a name that they let point here.
    fn host(&self, port: Port, headers: &HeaderMap) -> Option<String> {
        let given = headers.get(header::HOST)?.to_str().ok()?;
        let given = given.to_ascii_lowercase();
        let number = self.number(port);
        let own = match self.address.ip() {
            IpAddr::V4(ip) => ip.to_string(),
            IpAddr::V6(ip) => format!("[{ip}]"),
        };
        let mut hosts = [Some(own), self.record.trial.name.clone()].into_iter();
        hosts.find_map(|host| host.filter(|host| given == format!("{host}:{number}")))
    }

    async fn answer(&self, from: IpAddr, port: Port, request: Request<Incoming>) -> Answer {
        let Some(host) = self.host(port, request.headers()) else {
            return plain(StatusCode::MISDIRECTED_REQUEST, "wrong address");
        };
        let agent = request.headers().get(header::USER_AGENT);
        let agent = agent.and_then(|value| value.to_str().ok()).unwrap_or("");
        let device = device(agent);
        let path = request.uri().path().to_owned();
        if port == Port::Outside {
            self.say_once(format!(
                "{device} ({from}) opened the port that it has to refuse"
            ));
            return plain(
                StatusCode::OK,
                "This page must not open. The limit does not work.",
            );
        }
        if request.method() == Method::POST {
            let scheme = if port == Port::Start { "http" } else { "https" };
            let own = format!("{scheme}://{host}:{}", self.number(port));
            let origin = request.headers().get(header::ORIGIN);
            if origin.is_none_or(|origin| origin.as_bytes() != own.as_bytes()) {
                return plain(StatusCode::FORBIDDEN, "wrong origin");
            }
            let body = Limited::new(request.into_body(), MAX_BODY).collect().await;
            let said = body
                .ok()
                .map(|body| serde_json::from_slice(&body.to_bytes()));
            let Some(Ok(said)) = said else {
                return plain(StatusCode::BAD_REQUEST, "unreadable");
            };
            return match self.told(&path, device, said) {
                Ok(value) => with("application/json", value.to_string()),
                Err(error) => plain(StatusCode::BAD_REQUEST, &error.to_string()),
            };
        }
        let query = request.uri().query().unwrap_or("");
        self.page(from, port, &host, device, &path, query)
            .unwrap_or_else(|error| plain(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))
    }

    fn page(
        &self,
        from: IpAddr,
        port: Port,
        host: &str,
        device: &str,
        path: &str,
        query: &str,
    ) -> Fallible<Answer> {
        let trial = &self.record.trial;
        let app = format!("https://{host}:{}", self.number(Port::App));
        let outside = format!("https://{host}:{}", self.number(Port::Outside));
        Ok(match (port, path) {
            (_, "/trial.css") => with("text/css", include_str!("page/trial.css")),
            (_, "/shared.js") => script(include_str!("page/shared.js")),
            (_, "/icon-180.png") => png(include_bytes!("../../page/icon.png")),
            (_, "/icon-192.png") => png(include_bytes!("page/icon-192.png")),
            (_, "/icon-512.png") => png(include_bytes!("page/icon-512.png")),
            (Port::Start, "/") => {
                let html = include_str!("page/start.html")
                    .replace("{{app}}", &app)
                    .replace("{{fingerprint}}", &trial.fingerprint()?);
                page(html, &app)
            }
            (Port::Start, "/start.js") => script(include_str!("page/start.js")),
            (Port::Start, "/trial.mobileconfig") => {
                with("application/x-apple-aspen-config", trial.profile()?)
            }
            (Port::Start, "/murmur-trial.crt") => {
                let mut answer = with("application/x-x509-ca-cert", trial.ca()?);
                let name = "attachment; filename=\"murmur-trial.crt\"".parse()?;
                answer
                    .headers_mut()
                    .insert(header::CONTENT_DISPOSITION, name);
                answer
            }
            (Port::App, "/" | "/app") => {
                // Android sends the manifest to Google, and a code is a secret.
                let code = match device {
                    "Android" => None,
                    _ => Some(self.new_code(field(query, "who"))?),
                };
                let code = code.map_or(String::new(), |code| format!("?code={code}"));
                let html = include_str!("page/app.html")
                    .replace("{{manifest}}", &format!("/manifest.webmanifest{code}"))
                    .replace("{{outside}}", &outside)
                    .replace("{{key}}", &self.key);
                page(html, &outside)
            }
            (Port::App, "/app.js") => script(include_str!("page/app.js")),
            (Port::App, "/sw.js") => script(include_str!("page/sw.js")),
            (Port::App, "/manifest.webmanifest") => {
                let code = field(query, "code").filter(|code| is_id(code));
                let start = code.map_or("/app".into(), |code| format!("/app?code={code}"));
                let manifest =
                    include_str!("page/manifest.webmanifest").replace("{{start}}", &start);
                with("application/manifest+json", manifest)
            }
            (Port::App, "/tried") => {
                let tried = held(&self.tried).contains(&from.to_canonical());
                with("application/json", json!({ "tried": tried }).to_string())
            }
            // The start page may ask this, which it only can if the phone trusts it.
            (Port::App, "/ping") => with("text/plain", "murmur"),
            _ => plain(StatusCode::NOT_FOUND, "nothing here"),
        })
    }

    fn new_code(&self, who: Option<&str>) -> Fallible<String> {
        let mut random = [0; 16];
        fill(&mut random).map_err(|error| error.to_string())?;
        let code: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let mut codes = held(&self.codes);
        if codes.len() >= MOST_CODES {
            codes.clear();
        }
        let who = who.filter(|who| is_id(who)).unwrap_or_default();
        codes.insert(code.clone(), who.to_owned());
        Ok(code)
    }

    fn told(&self, path: &str, device: &str, said: Said) -> Fallible<Value> {
        if !is_id(&said.who) {
            return Err("who is this".into());
        }
        let device = format!("{device}{}", if said.app { ", app" } else { "" });
        match (path, said) {
            (
                "/report",
                Said {
                    who,
                    what: Some(what),
                    found: Some(found),
                    ..
                },
            ) => {
                let detail = printable(&found.detail, 200);
                self.record
                    .report(&who, &device, &what, Found { detail, ..found })?;
                Ok(json!({}))
            }
            (
                "/code",
                Said {
                    who,
                    code: Some(code),
                    ..
                },
            ) => {
                let owner = held(&self.codes).remove(&code);
                let owner = owner.ok_or("this code was used, or is unknown")?;
                Ok(json!({ "who": if owner.is_empty() { who } else { owner } }))
            }
            (
                "/subscribe",
                Said {
                    who,
                    subscription: Some(new),
                    ..
                },
            ) => {
                if !is_push_service(&new.endpoint) {
                    let host = printable(new.endpoint.split('/').nth(2).unwrap_or(""), 100);
                    return Err(format!("{host} is no push service that the trial knows").into());
                }
                if self.record.subscribe(&who, &device, new)? {
                    let _ = self.subscribed.send(());
                }
                Ok(json!({}))
            }
            _ => Err("unknown".into()),
        }
    }
}

pub fn acceptor(signed: &Signed) -> Fallible<TlsAcceptor> {
    let certificate = CertificateDer::from(STANDARD.decode(&signed.certificate)?);
    let key = PrivatePkcs8KeyDer::from(STANDARD.decode(&signed.key)?);
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key.into())?;
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

async fn accept(listener: TcpListener, site: Arc<Site>, port: Port, tls: Option<TlsAcceptor>) {
    loop {
        let Ok((stream, from)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        if site.off.load(Ordering::Relaxed) {
            continue;
        }
        let (site, tls) = (site.clone(), tls.clone());
        tokio::spawn(async move { connection(stream, from.ip(), site, port, tls).await });
    }
}

async fn connection(
    stream: TcpStream,
    from: IpAddr,
    site: Arc<Site>,
    port: Port,
    tls: Option<TlsAcceptor>,
) {
    let Some(tls) = tls else {
        return serve(stream, from, site, port).await;
    };
    if port == Port::Outside {
        held(&site.tried).insert(from.to_canonical());
    }
    match timeout(PATIENCE, tls.accept(stream)).await {
        Ok(Ok(stream)) => serve(stream, from, site, port).await,
        Ok(Err(error)) => {
            let which = match port {
                Port::Outside => "refused the certificate outside the limit, as it has to",
                _ => "did not accept the certificate of the app page",
            };
            site.say_once(format!("{from} {which}: {error}"));
        }
        Err(_) => {}
    }
}

async fn serve<S>(stream: S, from: IpAddr, site: Arc<Site>, port: Port)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let service = service_fn(|request| {
        let site = site.clone();
        async move { Ok::<_, Infallible>(site.answer(from, port, request).await) }
    });
    let served = http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(PATIENCE)
        // So that `off` counts at once.
        .keep_alive(false)
        .serve_connection(TokioIo::new(stream), service);
    let _ = timeout(PATIENCE * 4, served).await;
}
