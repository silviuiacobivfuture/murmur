//! Certificates with which phones can open murmur's page over https.
//!
//! An [`Authority`] exists only in memory. It signs one certificate for each
//! machine that can serve the page, and its key is gone as soon as it is dropped:
//! nothing here can write it down or send it. Its own certificate says for which
//! addresses and names it counts, so even one that somebody kept would open no other
//! website. A new machine or a new address needs a new authority.
//!
//! - `authority`: signing, for machines that sent the public half of their key.
//! - `key`: the key of one machine, which never leaves it.
//! - `check` and `limit`: what a machine looks at before it uses a certificate.
//! - `install`: what a phone installs, and the fingerprint that a Human compares.

mod authority;
mod check;
mod install;
mod key;
mod limit;

use std::{fmt, net::IpAddr};

pub use authority::{Authority, DAYS, Issued, issue};
pub use check::is_good;
pub use install::{fingerprint, profile};
pub use key::{Key, is_public_key};
pub use limit::is_near;

/// Where one machine serves the page.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub address: IpAddr,
    /// Its full name in the DNS of the tailnet, if it has one.
    pub name: Option<String>,
}

impl Place {
    pub fn new(address: IpAddr, name: Option<&str>) -> Self {
        let name = name.map(|name| name.trim_end_matches('.').to_ascii_lowercase());
        Self {
            address: address.to_canonical(),
            name: name.filter(|name| !name.is_empty()),
        }
    }
}

/// Says why, for a log. It never holds anything of a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CertError(String);

impl CertError {
    pub(crate) fn new(why: impl fmt::Display) -> Self {
        Self(why.to_string())
    }
}

impl fmt::Display for CertError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the certificate could not be made or used: {}", self.0)
    }
}

impl std::error::Error for CertError {}

impl From<rcgen::Error> for CertError {
    fn from(error: rcgen::Error) -> Self {
        Self::new(error)
    }
}

impl From<rustls::Error> for CertError {
    fn from(error: rustls::Error) -> Self {
        Self::new(error)
    }
}
