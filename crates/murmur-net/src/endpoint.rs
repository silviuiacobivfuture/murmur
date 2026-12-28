//! Opens and accepts connections, and decides who may do what on them.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use murmur_core::MachineId;
use quinn::{
    Connection, IdleTimeout, MtuDiscoveryConfig, TransportConfig, VarInt,
    congestion::BbrConfig,
    crypto::rustls::{HandshakeData, QuicClientConfig, QuicServerConfig},
};
use rustls::{
    client::{AlwaysResolvesClientRawPublicKeys, Resumption},
    crypto::CryptoProvider,
    pki_types::CertificateDer,
    version::TLS13,
};

use crate::{
    MachineKey, NetError,
    identity::machine_id,
    seats::{self, FIRST, Seats},
    verify::KeyVerifier,
};

pub(crate) const ALPN_MEMBER: &[u8] = b"murmur/1";
pub(crate) const ALPN_PAIR: &[u8] = b"murmur-pair/1";
pub(crate) const CLOSE_NOT_MEMBER: u32 = 1;
/// The side that receives this code must be updated.
pub(crate) const CLOSE_UPDATE_RECEIVER: u32 = 2;
/// The side that sends this code must be updated.
pub(crate) const CLOSE_UPDATE_SENDER: u32 = 3;

const KEEP_ALIVE: Duration = Duration::from_secs(5);
const IDLE_TIMEOUT_MILLIS: u32 = 15_000;
/// Largest UDP payload that fits the tailnet's 1280-byte packets over IPv6.
const TAILNET_PAYLOAD: u16 = 1232;
/// Files a machine sends to another at once. More have to wait.
pub const PARALLEL_FILES: u32 = 8;
const STREAM_WINDOW: u32 = 4 * 1024 * 1024;
/// Always leaves room for messages, even if no file is being read.
const CONNECTION_WINDOW: u32 = (PARALLEL_FILES + 1) * STREAM_WINDOW;
/// What anyone may make this machine buffer. Members get more once known.
const STRANGER_WINDOW: u32 = 2 * 1024 * 1024;
/// Streams a peer may have open at once: one for messages, one for each file.
const MESSAGE_STREAMS: u32 = 2;
const FILE_STREAMS: u32 = 32;
/// Wi-Fi and the tailnet reorder packets. With the usual thresholds, 3 packets
/// and 9/8 of a round trip, late packets count as lost and halve the speed.
const REORDERED_PACKETS: u32 = 64;
const REORDERED_ROUND_TRIPS: f32 = 2.0;

/// Current session membership.
pub trait Members: Send + Sync + 'static {
    fn contains(&self, machine: &MachineId) -> bool;
}

/// A connection to a machine that has proved it holds the key `id`.
#[derive(Debug, Clone)]
pub struct Peer {
    pub id: MachineId,
    pub connection: Connection,
}

impl Peer {
    fn new(connection: Connection) -> Result<Self, NetError> {
        let id = connection
            .peer_identity()
            .and_then(|identity| identity.downcast::<Vec<CertificateDer<'static>>>().ok())
            .and_then(|chain| machine_id(chain.first()?))
            .ok_or(NetError::WrongMachine)?;
        Ok(Self { id, connection })
    }

    /// Lets a member send at full speed.
    fn trusted(self) -> Self {
        self.connection.set_receive_window(CONNECTION_WINDOW.into());
        self
    }

    /// Closes the connection because the two versions share no protocol, and
    /// tells the other machine which of them is too old.
    pub fn close_outdated(&self, here: bool) {
        let code = if here {
            CLOSE_UPDATE_SENDER
        } else {
            CLOSE_UPDATE_RECEIVER
        };
        self.connection.close(code.into(), b"");
    }

    /// Why the connection ended, if it has. More exact than an error from one
    /// of its streams.
    pub fn end(&self) -> Option<NetError> {
        self.connection.close_reason().map(NetError::from)
    }

    /// A value only the two ends of this connection know. It ties password
    /// pairing to this connection.
    pub fn channel_binding(&self) -> Result<[u8; 32], NetError> {
        let mut binding = [0; 32];
        self.connection
            .export_keying_material(&mut binding, b"EXPORTER-murmur-pair", b"")
            .map_err(|_| NetError::Lost("the secure channel is not ready".into()))?;
        Ok(binding)
    }
}

/// An authenticated incoming connection.
#[derive(Debug)]
pub enum Accepted {
    /// Enrolled in the session.
    Member(Peer),
    /// Not trusted. May only attempt password pairing.
    Joiner(Peer),
}

/// An incoming connection whose handshake has not finished. Complete each one
/// on its own task so a slow peer cannot hold up the others.
pub struct Handshake {
    incoming: quinn::Incoming,
    seats: Arc<Seats>,
}

/// A connection that is ready, and the number of the endpoint it is for.
#[derive(Debug)]
pub struct Arrival {
    pub endpoint: u64,
    pub accepted: Accepted,
}

impl Handshake {
    pub fn address(&self) -> SocketAddr {
        self.incoming.remote_address()
    }

    /// Asks the other side to show that it really is at its address, which
    /// costs nothing here. Returns the handshake if it already did.
    pub fn prove_address(self) -> Option<Self> {
        if self.incoming.remote_address_validated() {
            return Some(self);
        }
        // It tries again with the proof, as a new handshake.
        let _ = self.incoming.retry();
        None
    }

    pub async fn complete(self) -> Result<Arrival, NetError> {
        let connection = self.incoming.await?;
        let data = connection
            .handshake_data()
            .and_then(|data| data.downcast::<HandshakeData>().ok());
        let (protocol, name) = data
            .map(|data| (data.protocol, data.server_name))
            .unwrap_or_default();
        let peer = Peer::new(connection)?;
        // It may have been closed since the handshake began.
        if let Some(seat) = self.seats.find(name.as_deref()) {
            let endpoint = seat.number;
            if protocol.as_deref() == Some(ALPN_PAIR) {
                let accepted = Accepted::Joiner(peer);
                return Ok(Arrival { endpoint, accepted });
            }
            if protocol.as_deref() == Some(ALPN_MEMBER) && seat.members.contains(&peer.id) {
                let accepted = Accepted::Member(peer.trusted());
                return Ok(Arrival { endpoint, accepted });
            }
        }
        peer.connection.close(CLOSE_NOT_MEMBER.into(), b"");
        Err(NetError::NotMember)
    }
}

/// How much this machine sends at once.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sending {
    /// Slows down whenever packets are lost.
    #[default]
    Careful,
    /// Goes by the speed it measures, so that a poor connection does not slow
    /// it down. quinn calls its version of this method, BBR, experimental.
    Fast,
}

/// The UDP port that all endpoints of a machine share.
pub struct Port {
    inner: quinn::Endpoint,
    provider: Arc<CryptoProvider>,
    /// For connections that this side opens.
    transport: Mutex<Arc<TransportConfig>>,
    seats: Arc<Seats>,
}

impl Port {
    /// Must be called within a Tokio runtime.
    pub fn bind(address: SocketAddr) -> Result<Arc<Self>, NetError> {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let seats = Arc::new(Seats::default());
        let sending = Sending::default();
        let server = server_config(&seats, &provider, Arc::new(transport(sending)))?;
        let inner = quinn::Endpoint::server(server, address)
            .map_err(|error| NetError::Bind(format!("{address}: {error}")))?;
        Ok(Arc::new(Self {
            inner,
            provider,
            transport: Mutex::new(Arc::new(dialling(sending))),
            seats,
        }))
    }

    /// Lets one more session use this port. The first one also gets the
    /// connections of machines that know only one.
    pub fn open(self: &Arc<Self>, key: MachineKey, members: Arc<dyn Members>) -> Endpoint {
        Endpoint {
            number: self.seats.add(key.certified(), members),
            port: self.clone(),
            key,
        }
    }

    /// Applies to connections made from now on.
    pub fn set_sending(&self, sending: Sending) -> Result<(), NetError> {
        let transport = Arc::new(transport(sending));
        let server = server_config(&self.seats, &self.provider, transport)?;
        self.inner.set_server_config(Some(server));
        *self.transport() = Arc::new(dialling(sending));
        Ok(())
    }

    fn transport(&self) -> MutexGuard<'_, Arc<TransportConfig>> {
        self.transport
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn local_address(&self) -> Result<SocketAddr, NetError> {
        self.inner
            .local_addr()
            .map_err(|error| NetError::Bind(error.to_string()))
    }

    /// Returns `None` once the port is closed.
    pub async fn accept(&self) -> Option<Handshake> {
        Some(Handshake {
            incoming: self.inner.accept().await?,
            seats: self.seats.clone(),
        })
    }

    /// Closes every connection and waits for peers to be told.
    pub async fn close(&self) {
        self.inner.close(VarInt::from_u32(0), b"");
        self.inner.wait_idle().await;
    }
}

/// One session's use of the port, with its own key.
pub struct Endpoint {
    port: Arc<Port>,
    number: u64,
    key: MachineKey,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        self.port.seats.remove(self.number);
    }
}

impl Endpoint {
    /// Tells this endpoint apart from others on the same port.
    pub fn number(&self) -> u64 {
        self.number
    }

    pub fn port(&self) -> &Arc<Port> {
        &self.port
    }

    /// Which session others reach here from now on.
    pub fn serve(&self, session: Option<&[u8; 16]>) {
        let name = session.map(seats::name);
        self.port.seats.rename(self.number, name);
    }

    /// Connects to an enrolled machine and checks that it is that machine.
    pub async fn connect(
        &self,
        address: SocketAddr,
        session: &[u8; 16],
        id: MachineId,
    ) -> Result<Peer, NetError> {
        let name = seats::name(session);
        let peer = self.dial(address, &name, ALPN_MEMBER, Some(id)).await?;
        Ok(peer.trusted())
    }

    /// Connects to a machine not yet trusted, for password pairing only. Without
    /// a session it gets to the first one there.
    pub async fn connect_to_pair(
        &self,
        address: SocketAddr,
        session: Option<&[u8; 16]>,
    ) -> Result<Peer, NetError> {
        let name = session.map_or_else(|| FIRST.to_owned(), seats::name);
        self.dial(address, &name, ALPN_PAIR, None).await
    }

    async fn dial(
        &self,
        address: SocketAddr,
        name: &str,
        alpn: &[u8],
        expected: Option<MachineId>,
    ) -> Result<Peer, NetError> {
        let mut tls = rustls::ClientConfig::builder_with_provider(self.port.provider.clone())
            .with_protocol_versions(&[&TLS13])
            .map_err(|_| NetError::InvalidKey)?
            .dangerous()
            .with_custom_certificate_verifier(KeyVerifier::new(
                self.port.provider.clone(),
                expected,
            ))
            .with_client_cert_resolver(Arc::new(AlwaysResolvesClientRawPublicKeys::new(
                self.key.certified(),
            )));
        tls.alpn_protocols = vec![alpn.to_vec()];
        tls.resumption = Resumption::disabled();
        let crypto = QuicClientConfig::try_from(tls).map_err(|_| NetError::InvalidKey)?;
        let mut config = quinn::ClientConfig::new(Arc::new(crypto));
        config.transport_config(self.port.transport().clone());
        let connection = self
            .port
            .inner
            .connect_with(config, address, name)
            .map_err(|error| NetError::Lost(error.to_string()))?
            .await
            .map_err(|error| match error {
                // Raised by our own verifier when the key is not the expected one.
                quinn::ConnectionError::TransportError(_) if expected.is_some() => {
                    NetError::WrongMachine
                }
                other => other.into(),
            })?;
        Peer::new(connection)
    }
}

fn server_config(
    seats: &Arc<Seats>,
    provider: &Arc<CryptoProvider>,
    transport: Arc<TransportConfig>,
) -> Result<quinn::ServerConfig, NetError> {
    let mut tls = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&TLS13])
        .map_err(|_| NetError::InvalidKey)?
        .with_client_cert_verifier(KeyVerifier::new(provider.clone(), None))
        .with_cert_resolver(seats.clone());
    tls.alpn_protocols = vec![ALPN_MEMBER.to_vec(), ALPN_PAIR.to_vec()];
    tls.send_tls13_tickets = 0;
    let crypto = QuicServerConfig::try_from(tls).map_err(|_| NetError::InvalidKey)?;
    let mut config = quinn::ServerConfig::with_crypto(Arc::new(crypto));
    config.transport_config(transport);
    Ok(config)
}

/// One side is enough to keep a connection alive, since the other one answers.
/// If both do, it takes more than twice the packets.
fn dialling(sending: Sending) -> TransportConfig {
    let mut transport = transport(sending);
    transport.keep_alive_interval(Some(KEEP_ALIVE));
    transport
}

fn transport(sending: Sending) -> TransportConfig {
    let mut discovery = MtuDiscoveryConfig::default();
    discovery.upper_bound(TAILNET_PAYLOAD);
    let mut config = TransportConfig::default();
    config
        .max_idle_timeout(Some(IdleTimeout::from(VarInt::from_u32(
            IDLE_TIMEOUT_MILLIS,
        ))))
        .mtu_discovery_config(Some(discovery))
        .stream_receive_window(STREAM_WINDOW.into())
        .receive_window(STRANGER_WINDOW.into())
        .max_concurrent_uni_streams(MESSAGE_STREAMS.into())
        .max_concurrent_bidi_streams(FILE_STREAMS.into())
        .send_window(CONNECTION_WINDOW.into())
        .packet_threshold(REORDERED_PACKETS)
        .time_threshold(REORDERED_ROUND_TRIPS);
    if sending == Sending::Fast {
        config.congestion_controller_factory(Arc::new(BbrConfig::default()));
    }
    config
}
