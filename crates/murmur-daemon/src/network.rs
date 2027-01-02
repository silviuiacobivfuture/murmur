//! Where to look for this user's other machines.

use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
};

use murmur_tailnet::Client;

use crate::DaemonError;

/// UDP port every machine listens on, unless told otherwise.
pub const PORT: u16 = 47_800;

#[derive(Debug, Clone)]
pub enum Network {
    /// All machines of a room must use the same port.
    Tailnet { client: Client, port: u16 },
    /// A fixed set of addresses, for tests.
    Fixed(Arc<Mutex<Vec<SocketAddr>>>),
    /// The same, with a client that tells which net this is.
    FixedNet(Arc<Mutex<Vec<SocketAddr>>>, Client),
    /// The machines of several people, for tests. Each with its account, and the own one.
    Near(Arc<Mutex<Vec<(SocketAddr, String)>>>, String),
}

impl Network {
    pub fn tailnet(port: u16) -> Self {
        let client = Client::default();
        Self::Tailnet { client, port }
    }

    pub(crate) fn client(&self) -> Option<&Client> {
        match self {
            Self::Tailnet { client, .. } | Self::FixedNet(_, client) => Some(client),
            Self::Fixed(_) | Self::Near(..) => None,
        }
    }

    /// Where to listen. Uses all interfaces because the tailnet address can
    /// appear or change later; every connection is authenticated anyway.
    pub(crate) fn listen_address(&self) -> SocketAddr {
        match self {
            Self::Tailnet { port, .. } => (Ipv4Addr::UNSPECIFIED, *port).into(),
            Self::Fixed(_) | Self::FixedNet(..) | Self::Near(..) => (Ipv4Addr::LOCALHOST, 0).into(),
        }
    }

    pub(crate) fn bound(&self, address: SocketAddr) {
        if let Self::Fixed(addresses) | Self::FixedNet(addresses, _) = self {
            addresses
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(address);
        }
        if let Self::Near(all, own) = self {
            let mut all = all.lock().unwrap_or_else(PoisonError::into_inner);
            all.push((address, own.clone()));
        }
    }

    fn near(&self, is_own: bool) -> Vec<(SocketAddr, String)> {
        let Self::Near(all, own) = self else {
            return Vec::new();
        };
        let all = all.lock().unwrap_or_else(PoisonError::into_inner);
        let found = all.iter().filter(|(_, whose)| (whose == own) == is_own);
        found.cloned().collect()
    }

    /// Computers of others that are online, and whose they are as the net says.
    pub(crate) async fn neighbours(
        &self,
    ) -> Result<Vec<(SocketAddr, Option<String>)>, DaemonError> {
        Ok(match self {
            Self::Tailnet { client, port } => {
                let status = client.status().await?;
                let found = status.neighbours().filter_map(|node| {
                    let ip = node.addresses.iter().find(|ip| ip.is_ipv4())?;
                    let account = status.account(node).map(str::to_owned);
                    Some(((*ip, *port).into(), account))
                });
                found.collect()
            }
            Self::Fixed(_) | Self::FixedNet(..) => Vec::new(),
            Self::Near(..) => {
                let others = self.near(false).into_iter();
                others.map(|(at, whose)| (at, Some(whose))).collect()
            }
        })
    }

    /// Who is at an address, as far as the net knows: an account, or else the address.
    /// What they say about themselves does not count.
    pub(crate) async fn source(&self, address: SocketAddr) -> String {
        let ip = address.ip().to_canonical();
        let account = match self {
            Self::Tailnet { client, .. } => {
                let status = client.status().await.ok();
                status.and_then(|status| {
                    let mut nodes = status.peers.iter();
                    let node = nodes.find(|node| node.addresses.contains(&ip))?;
                    status.account(node).map(str::to_owned)
                })
            }
            Self::Fixed(_) | Self::FixedNet(..) => None,
            Self::Near(..) => {
                let mut others = self.near(false).into_iter();
                others
                    .find(|(at, _)| *at == address)
                    .map(|(_, whose)| whose)
            }
        };
        account.unwrap_or_else(|| ip.to_string())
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
            Self::Fixed(_) | Self::FixedNet(..) | Self::Near(..) => Ok(bound),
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
            Self::Near(..) => Ok(self.near(true).into_iter().map(|(at, _)| at).collect()),
        }
    }

    /// Whether an address is one of `own`, this user's machines.
    pub(crate) fn includes(&self, own: &HashSet<SocketAddr>, address: SocketAddr) -> bool {
        match self {
            Self::Tailnet { port, .. } => own.contains(&(address.ip(), *port).into()),
            // Here all machines share one IP address.
            Self::Fixed(_) | Self::FixedNet(..) | Self::Near(..) => own.contains(&address),
        }
    }
}
