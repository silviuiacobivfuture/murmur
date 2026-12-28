//! Connections: which certificates are trusted and which addresses are reached.

use std::sync::Arc;

use ureq::{
    Agent, Error,
    config::Config,
    http::Uri,
    tls::{PemItem, RootCerts, TlsConfig, parse_pem},
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

use crate::{Limits, PlaneError, address::is_private};

/// Finds the addresses of a server. Without encryption only private ones are
/// used, whatever a name leads to at that moment.
#[derive(Debug)]
struct Finder {
    secure: bool,
    system: DefaultResolver,
}

/// Marks a name that leads to a public address.
#[derive(Debug)]
pub(crate) struct Public;

impl std::fmt::Display for Public {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a public address")
    }
}

impl std::error::Error for Public {}

impl Resolver for Finder {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let found = self
            .system
            .resolve(uri, config, timeout)
            .map_err(|error| match error {
                Error::Io(_) => Error::HostNotFound,
                other => other,
            })?;
        if !self.secure && found.iter().any(|address| !is_private(address.ip())) {
            return Err(Error::Other(Box::new(Public)));
        }
        Ok(found)
    }
}

/// The certificates in a PEM file.
pub(crate) fn authorities(pem: &[u8]) -> Result<RootCerts, PlaneError> {
    let mut found = Vec::new();
    for item in parse_pem(pem) {
        match item.map_err(|_| PlaneError::CertificateFile)? {
            PemItem::Certificate(one) => found.push(one),
            _ => return Err(PlaneError::CertificateFile),
        }
    }
    if found.is_empty() {
        return Err(PlaneError::CertificateFile);
    }
    Ok(RootCerts::new_with_certs(&found))
}

pub(crate) fn agent(secure: bool, roots: RootCerts, limits: &Limits) -> Agent {
    let tls = TlsConfig::builder()
        .root_certs(roots)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    let mut config = Agent::config_builder()
        .tls_config(tls)
        .user_agent("murmur")
        .http_status_as_error(false)
        // A redirect could lead the key to another server.
        .max_redirects(0)
        .max_redirects_will_error(false)
        // A connection that was kept can be dead without anybody knowing, and then
        // a change that never left would count as uncertain.
        .max_idle_connections(0)
        .timeout_resolve(Some(limits.connect))
        .timeout_connect(Some(limits.connect))
        .timeout_global(Some(limits.answer));
    if !secure {
        config = config.proxy(None);
    }
    let finder = Finder {
        secure,
        system: DefaultResolver::default(),
    };
    Agent::with_parts(config.build(), DefaultConnector::default(), finder)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Asked for directly, because `Address` refuses it before. A name can lead
    /// there as well. It ends before anything is sent.
    #[test]
    fn public_addresses_are_not_reached_without_encryption() {
        let agent = agent(false, RootCerts::PlatformVerifier, &Limits::default());
        let error = agent.get("http://203.0.113.1/").call().unwrap_err();
        assert!(matches!(error, Error::Other(inner) if inner.is::<Public>()));
    }

    #[test]
    fn only_certificates_are_taken() {
        for bad in ["", "hello", "-----BEGIN CERTIFICATE-----\nx"] {
            assert_eq!(
                authorities(bad.as_bytes()).unwrap_err(),
                PlaneError::CertificateFile
            );
        }
        let key = include_bytes!("../tests/common/server.key");
        assert!(authorities(key).is_err());
        assert!(authorities(include_bytes!("../tests/common/authority.pem")).is_ok());
    }
}
