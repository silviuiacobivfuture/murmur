//! Domain types and rules for murmur. This crate performs no I/O.

mod address;
mod clock;
mod error;
mod policy;
mod popups;
pub mod quote;
mod sync;
mod text;

pub use address::{Address, Label, Recipient};
pub use clock::{Clock, Timestamp};
pub use error::{CoreError, Diagnostic, render};
pub use policy::{Policy, PolicySource, Resolved};
pub use popups::Popups;
pub use sync::{Entry, MachineId, Range, VersionVector};
pub use text::{answer_text, is_hidden};
