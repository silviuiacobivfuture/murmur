//! Encrypted, mutually authenticated connections between machines.
//!
//! A machine's TLS identity is its raw Ed25519 public key, so there are no
//! certificates to issue, expire or renew.

mod endpoint;
mod error;
mod frame;
mod identity;
mod peer;
mod seats;
mod verify;

pub use endpoint::{
    Accepted, Arrival, Endpoint, Handshake, Members, PARALLEL_FILES, Port, Sending,
};
pub use error::NetError;
pub use frame::{MAX_FRAME, read_frame, write_frame};
pub use identity::{MachineKey, verify_signature};
pub use peer::Peer;
