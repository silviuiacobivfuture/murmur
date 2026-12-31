//! Password pairing. The password never crosses the network, and machines store
//! only a verifier. Built on OPAQUE (RFC 9807).

mod attempts;
mod context;
mod error;
mod handshake;
mod pin;
mod suite;

pub use attempts::Attempts;
pub use context::{Asking, Bind, Context};
pub use error::PairError;
pub use handshake::{Joiner, MIN_PASSWORD_CHARS, Pending, SharedKey, Verifier};
pub use pin::{check_pin, hash_pin};
