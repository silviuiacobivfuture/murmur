//! Files that go along with a message.

use serde::{Deserialize, Serialize};

/// A file, identified by the BLAKE3 hash of its contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub hash: [u8; 32],
    pub size: u64,
    /// A display name chosen by the sender. Never use it as a path.
    pub name: String,
    pub media_type: String,
}

impl Attachment {
    /// The type of a folder, whose contents are a tar archive.
    pub const FOLDER: &str = "application/x-murmur-folder";

    pub fn is_folder(&self) -> bool {
        self.media_type == Self::FOLDER
    }
}
