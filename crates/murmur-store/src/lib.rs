//! Encrypted, durable storage for murmur's log and settings.
//!
//! Values are encrypted. Machine IDs, sequence numbers, timestamps, setting
//! names and value sizes are not.

mod blobs;
mod carry;
mod codec;
mod database;
mod error;
mod file_name;
mod folder;
mod partial;
mod pick;
mod seal;
mod sealed_file;
mod space;
mod store;
mod tidy;
mod timeline;

pub use blobs::{Blobs, CHUNK, Hash, Reader};
pub use carry::{Kept, Snapshot};
pub use database::{Disk, Space};
pub use error::StoreError;
pub use folder::{Packed, folder_size};
pub use partial::Partial;
pub use pick::Place;
pub use sealed_file::{SealedFile, SealedReader, Seed};
pub use space::{AUTOMATIC_DOWNLOADS, Limits, Refusal, Reservation};
pub use store::{Batch, Shown, Store, Stored};
pub use tidy::{Tidied, nearly_full, spare};
