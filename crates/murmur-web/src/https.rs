//! Https on the same port as http. The first byte of a connection tells which of
//! the two it is.

use std::{sync::Arc, time::Duration};

use hyper::http::{Extensions, request::Parts};
use rustls::{
    ServerConfig,
    crypto::aws_lc_rs::default_provider,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    version::TLS13,
};
use tokio::{net::TcpStream, sync::watch, time::timeout};
use tokio_rustls::{TlsAcceptor, server::TlsStream};

use crate::WebError;

/// Every TLS connection begins with it, and no HTTP request does.
const HANDSHAKE: u8 = 0x16;
/// For the whole handshake, which needs one round trip.
const PATIENCE: Duration = Duration::from_secs(10);

/// How a request came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scheme {
    Http,
    Https,
}

impl Scheme {
    pub fn prefix(self) -> &'static str {
        match self {
            Self::Http => "http://",
            Self::Https => "https://",
        }
    }

    /// The server notes it on every request.
    pub fn of(request: &Extensions) -> Self {
        request.get().copied().unwrap_or(Self::Http)
    }

    pub fn is_secure(request: &Parts) -> bool {
        Self::of(&request.extensions) == Self::Https
    }
}

/// The certificate of the page, if this machine has one. The daemon can change it
/// while the page is open. Without one there is only http.
#[derive(Clone)]
pub struct Https(watch::Sender<Option<Arc<ServerConfig>>>);

impl Default for Https {
    fn default() -> Self {
        Self(watch::Sender::new(None))
    }
}

impl Https {
    /// Both as DER, the key as PKCS #8. Connections that are open keep the
    /// certificate they began with.
    pub fn turn_on(&self, certificate: &[u8], key: &[u8]) -> Result<(), WebError> {
        let failed = |error: rustls::Error| WebError::Io(error.to_string());
        let certificate = CertificateDer::from(certificate.to_vec());
        let key = PrivatePkcs8KeyDer::from(key.to_vec());
        let mut config = ServerConfig::builder_with_provider(Arc::new(default_provider()))
            .with_protocol_versions(&[&TLS13])
            .map_err(failed)?
            .with_no_client_auth()
            .with_single_cert(vec![certificate], key.into())
            .map_err(failed)?;
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        self.0.send_replace(Some(Arc::new(config)));
        Ok(())
    }

    /// Also ends the connections that are open.
    pub fn turn_off(&self) {
        self.0.send_replace(None);
    }

    pub fn is_on(&self) -> bool {
        self.0.borrow().is_some()
    }

    pub(crate) async fn turned_off(&self) {
        // It cannot fail, since this keeps the sender.
        let _ = self.0.subscribe().wait_for(Option::is_none).await;
    }

    /// `None` if there is no certificate, or whoever connected does not go on.
    pub(crate) async fn accept(&self, stream: TcpStream) -> Option<TlsStream<TcpStream>> {
        let config = self.0.borrow().clone()?;
        let accepted = timeout(PATIENCE, TlsAcceptor::from(config).accept(stream));
        accepted.await.ok()?.ok()
    }
}

/// Looks at the first byte and leaves it there. `None` if none comes in time.
pub(crate) async fn scheme_of(stream: &TcpStream, patience: Duration) -> Option<Scheme> {
    let mut first = [0];
    match timeout(patience, stream.peek(&mut first)).await {
        Ok(Ok(1)) if first[0] == HANDSHAKE => Some(Scheme::Https),
        Ok(Ok(1)) => Some(Scheme::Http),
        _ => None,
    }
}
