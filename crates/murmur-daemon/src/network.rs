//! Where to look for this user's other machines.

use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use murmur_tailnet::Client;

use crate::DaemonError;

/// UDP port every machine listens on, unless told otherwise.
pub const PORT: u16 = 47_800;

#[derive(Debug, Clone)]
pub enum Network {
    /// All machines of a session must use the same port.
    Tailnet { client: Client, port: u16 },
    /// A fixed set of addresses, for tests.
    Fixed(Arc<Mutex<Vec<SocketAddr>>>),
    /// The same, with a client that tells which net this is.
    FixedNet(Arc<Mutex<Vec<SocketAddr>>>, Client),
}

impl Network {
    pub fn tailnet(port: u16) -> Self {
        let client = Client::default();
        Self::Tailnet { client, port }
    }

    pub(crate) fn client(&self) -> Option<&Client> {
        match self {
            Self::Tailnet { client, .. } | Self::FixedNet(_, client) => Some(client),
            Self::Fixed(_) => None,
        }
    }

    /// Where to listen. Uses all interfaces because the tailnet address can
    /// appear or change later; every connection is authenticated anyway.
    pub(crate) fn listen_address(&self) -> SocketAddr {
        match self {
            Self::Tailnet { port, .. } => (Ipv4Addr::UNSPECIFIED, *port).into(),
            Self::Fixed(_) | Self::FixedNet(..) => (Ipv4Addr::LOCALHOST, 0).into(),
        }
    }

    pub(crate) fn bound(&self, address: SocketAddr) {
        if let Self::Fixed(addresses) | Self::FixedNet(addresses, _) = self {
            addresses
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(address);
        }
    }

    /// Where other machines reach this one.
    pub(crate) async fn own_address(&self, bound: SocketAddr) -> Result<SocketAddr, DaemonError> {
        match self {
            Self::Tailnet { client, port } => {
                let this = client.status().await?.this;
                let ip = this.addresses.iter().find(|ip| ip.is_ipv4());
                let ip = ip.or(this.addresses.first());
                Ok((*ip.ok_or(murmur_net::NetError::Unreachable)?, *port).into())
            }
            Self::Fixed(_) | Self::FixedNet(..) => Ok(bound),
        }
    }

    /// Addresses of this user's other machines that are online.
    pub(crate) async fn candidates(&self) -> Result<Vec<SocketAddr>, DaemonError> {
        match self {
            Self::Tailnet { client, port } => {
                let status = client.status().await?;
                Ok(status
                    .candidates()
                    .filter_map(|node| node.addresses.iter().find(|ip| ip.is_ipv4()))
                    .map(|&ip| (ip, *port).into())
                    .collect())
            }
            Self::Fixed(addresses) | Self::FixedNet(addresses, _) => Ok(addresses
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()),
        }
    }

    /// Whether an address is one of `own`, this user's machines.
    pub(crate) fn includes(&self, own: &HashSet<SocketAddr>, address: SocketAddr) -> bool {
        match self {
            Self::Tailnet { port, .. } => own.contains(&(address.ip(), *port).into()),
            // Here all machines share one IP address.
            Self::Fixed(_) | Self::FixedNet(..) => own.contains(&address),
        }
    }

    /// Time for a stranger to complete everything it may do. Joining includes
    /// stretching the password, which a slow machine needs seconds for.
    pub(crate) fn guest_time(&self) -> Duration {
        match self {
            Self::Tailnet { .. } => Duration::from_secs(10),
            Self::Fixed(_) | Self::FixedNet(..) => Duration::from_secs(4),
        }
    }
}
