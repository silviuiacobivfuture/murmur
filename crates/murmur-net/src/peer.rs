//! The other end of a connection.

use murmur_core::MachineId;
use quinn::Connection;
use rustls::pki_types::CertificateDer;

use crate::{
    NetError,
    endpoint::{CLOSE_UPDATE_RECEIVER, CLOSE_UPDATE_SENDER, CONNECTION_WINDOW},
    identity::machine_id,
};

/// A connection to a machine that has proved it holds the key `id`.
#[derive(Debug, Clone)]
pub struct Peer {
    pub id: MachineId,
    pub connection: Connection,
}

impl Peer {
    pub(crate) fn new(connection: Connection) -> Result<Self, NetError> {
        let id = connection
            .peer_identity()
            .and_then(|identity| identity.downcast::<Vec<CertificateDer<'static>>>().ok())
            .and_then(|chain| machine_id(chain.first()?))
            .ok_or(NetError::WrongMachine)?;
        Ok(Self { id, connection })
    }

    /// Lets a member send at full speed.
    pub(crate) fn trusted(self) -> Self {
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
