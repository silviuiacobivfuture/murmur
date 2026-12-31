//! What a phone sees of the pages over https.

use std::sync::Arc;

use base64::{Engine, engine::general_purpose::STANDARD};
use murmur_proto::{AppAsk, Request, RoleFacts, Status, TrustFacts};
use rustls::{
    ClientConfig, RootCertStore, crypto::aws_lc_rs::default_provider, pki_types::CertificateDer,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_rustls::{TlsConnector, client::TlsStream};

use super::{Machine, pages::page_of};

pub async fn switch(machine: &Machine, enabled: bool) {
    let request = Request::App(AppAsk::Set { enabled });
    machine.ask(request).await.unwrap();
}

fn roles<'a>(status: &'a Status, name: &str) -> Option<&'a RoleFacts> {
    let mut machines = status.machines.iter();
    let machine = machines.find(|machine| machine.name.as_str() == name)?;
    machine.facts.as_ref()?.roles.as_ref()
}

/// What a machine says about its https, as `seen_by` knows it.
pub fn trust(status: &Status, name: &str) -> TrustFacts {
    let facts = roles(status, name).and_then(|roles| roles.trust.clone());
    facts.unwrap_or_default()
}

/// Its address over https, once it is known.
pub async fn until_secure(seen_by: &Machine, name: &str) -> Secure {
    let what = format!("{name} has https");
    let is_there = |s: &Status| roles(s, name).is_some_and(|r| r.secure_url.is_some());
    let status = seen_by.until(&what, is_there).await;
    let url = roles(&status, name).unwrap().secure_url.clone().unwrap();
    let authority = &trust(&status, name).authorities[0].certificate;
    let host = url.strip_prefix("https://").unwrap();
    Secure {
        host: host.trim_end_matches('/').into(),
        authority: STANDARD.decode(authority).unwrap(),
    }
}

/// Https is off on a machine whose page, or whose sign to it, is still there.
pub async fn until_plain(machine: &Machine, name: &str) {
    let is_off = |s: &Status| roles(s, name).is_some_and(|r| r.secure_url.is_none());
    machine.until("https is off", is_off).await;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secure {
    pub host: String,
    /// What the phone installed.
    pub authority: Vec<u8>,
}

impl Secure {
    pub fn at(&self, host: &str) -> Self {
        Self {
            host: host.into(),
            ..self.clone()
        }
    }

    /// Fails as a browser would.
    pub async fn connect(&self) -> std::io::Result<TlsStream<TcpStream>> {
        let mut roots = RootCertStore::empty();
        let authority = CertificateDer::from(self.authority.clone());
        roots.add(authority).unwrap();
        let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let (ip, _) = self.host.rsplit_once(':').unwrap();
        let stream = TcpStream::connect(&self.host).await?;
        let connector = TlsConnector::from(Arc::new(config));
        let name = ip.to_owned().try_into().unwrap();
        connector.connect(name, stream).await
    }

    /// The whole answer to a request with these further lines and this body.
    pub async fn send(&self, begin: &str, more: &str, body: &str) -> std::io::Result<String> {
        let host = &self.host;
        let request = format!(
            "{begin} HTTP/1.1\r\nHost: {host}\r\nOrigin: https://{host}\r\n{more}\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        let mut stream = self.connect().await?;
        stream.write_all(request.as_bytes()).await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        Ok(answer)
    }
}

/// The page there over http, which has to work whatever happens to https.
pub async fn is_open_over_http(machine: &Machine) -> bool {
    let host = page_of(machine).await;
    let page = super::pages::open(&host, "/").await.unwrap();
    page.starts_with("HTTP/1.1 200")
}
