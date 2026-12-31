//! A phone that opens the page over https, and signs what it asks for.

use std::{
    net::IpAddr,
    sync::Arc,
    time::{SystemTime, UNIX_EPOCH},
};

use aws_lc_rs::{
    digest::{SHA256, digest},
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use murmur_cert::{Issued, Key, Place, issue};
use rustls::{
    ClientConfig, RootCertStore, crypto::aws_lc_rs::default_provider, pki_types::CertificateDer,
};
use tokio::net::TcpStream;
use tokio_rustls::{TlsConnector, client::TlsStream};

use crate::common::{
    Setup,
    http::{Answer, converse},
};

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A certificate for the page of a test, and what a phone installs for it.
pub fn certificate() -> (Vec<u8>, Vec<u8>, Key) {
    let key = Key::new().unwrap();
    let place = Place::new(IpAddr::from([127, 0, 0, 1]), None);
    let Issued {
        authority,
        mut certificates,
        ..
    } = issue(&[(key.public(), place)]).unwrap();
    (authority, certificates.remove(0), key)
}

pub fn turn_on(setup: &Setup) -> Vec<u8> {
    let (authority, certificate, key) = certificate();
    let secret = key.secret().unwrap();
    setup.https.turn_on(&certificate, &secret).unwrap();
    authority
}

/// Fails as a browser would.
pub async fn connect(host: &str, authority: &[u8]) -> std::io::Result<TlsStream<TcpStream>> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(authority)).unwrap();
    let config = ClientConfig::builder_with_provider(Arc::new(default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let (ip, _) = host.rsplit_once(':').unwrap();
    let name = ip.to_owned().try_into().unwrap();
    let stream = TcpStream::connect(host).await?;
    TlsConnector::from(Arc::new(config))
        .connect(name, stream)
        .await
}

pub struct Phone<'a> {
    pub setup: &'a Setup,
    pub authority: Vec<u8>,
    pub cookie: String,
    pub key: EcdsaKeyPair,
}

impl<'a> Phone<'a> {
    pub fn new(setup: &'a Setup, authority: &[u8], cookie: &str) -> Self {
        Self {
            setup,
            authority: authority.to_vec(),
            cookie: cookie.into(),
            key: EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap(),
        }
    }

    pub async fn send(&self, method: &str, path: &str, more: &str, body: &[u8]) -> Answer {
        let (host, cookie) = (&self.setup.host, &self.cookie);
        let kind = match path.contains("/upload") {
            true => "application/octet-stream",
            false => "application/json",
        };
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: https://{host}\r\n\
             Cookie: {cookie}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n{more}\
             Connection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        request.extend(body);
        let stream = connect(host, &self.authority).await.unwrap();
        converse(stream, &request).await
    }

    /// What it has to say beside a request.
    pub async fn sign(&self, method: &str, path: &str, body: &[u8]) -> String {
        let answer = self.send("GET", "/api/nonce", "", b"").await;
        assert_eq!(answer.status, 200, "{}", answer.text());
        let fresh: serde_json::Value = serde_json::from_slice(&answer.body).unwrap();
        let nonce = fresh["nonce"].as_str().unwrap();
        let time = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let time = time.as_millis();
        let once = &hex(digest(
            &SHA256,
            format!("{:?}", std::time::Instant::now()).as_bytes(),
        )
        .as_ref())[..32];
        let body = hex(digest(&SHA256, body).as_ref());
        let text = format!("murmur-phone-v1\n{method}\n{path}\n{time}\n{nonce}\n{once}\n{body}");
        let signature = self.key.sign(&SystemRandom::new(), text.as_bytes());
        let signature = URL_SAFE_NO_PAD.encode(signature.unwrap());
        format!("{time}.{nonce}.{once}.{body}.{signature}")
    }

    /// Asks as the page does: signed.
    pub async fn ask(&self, method: &str, path: &str, body: &[u8]) -> Answer {
        let said = self.sign(method, path, body).await;
        let more = format!("X-Murmur-Signed: {said}\r\n");
        self.send(method, path, &more, body).await
    }

    /// The body that gives the page the public half of its key.
    pub fn introduction(&self) -> String {
        let key = URL_SAFE_NO_PAD.encode(self.key.public_key().as_ref());
        format!(r#"{{"key":"{key}"}}"#)
    }

    pub async fn register(&self) -> Answer {
        self.ask("POST", "/api/key", self.introduction().as_bytes())
            .await
    }
}

/// The code of the error, if it is one.
pub fn code(answer: &Answer) -> String {
    let said: serde_json::Value = serde_json::from_slice(&answer.body).unwrap_or_default();
    said["code"].as_str().unwrap_or_default().to_owned()
}
