//! A text with its versions.

use murmur_core::MachineId;
use murmur_proto::{Author, ContextEntry, KEPT_CONTEXTS};

/// Who wrote a text, on which machine, and when.
pub(crate) type By = (Author, MachineId, u64);

/// What belongs to a new version beside its text.
#[derive(Debug, Clone, Default)]
pub(crate) struct Stamp {
    pub(crate) id: String,
    /// The version that the writer saw. `None` if older programs did not say.
    pub(crate) over: Option<String>,
    pub(crate) from: Option<String>,
}

#[derive(Debug, Clone)]
pub(crate) struct Version {
    pub(crate) id: String,
    pub(crate) text: String,
    pub(crate) by: By,
    pub(crate) from: Option<String>,
    /// See `ContextVersion::unseen`.
    pub(crate) unseen: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Text {
    pub(crate) text: String,
    pub(crate) by: Option<By>,
    pub(crate) before: Option<String>,
    /// The oldest first. The last one is the text of now.
    pub(crate) versions: Vec<Version>,
}

impl Text {
    pub(crate) fn write(&mut self, new: Option<&String>, by: &By, stamp: Stamp) {
        let Some(new) = new.filter(|new| **new != self.text) else {
            return;
        };
        let old = std::mem::replace(&mut self.text, new.clone());
        self.before = self.by.is_some().then_some(old);
        self.by = Some(by.clone());
        let unseen = is_unseen(self.id(), stamp.over.as_deref());
        self.versions.push(Version {
            id: stamp.id,
            text: new.clone(),
            by: by.clone(),
            from: stamp.from,
            unseen,
        });
        let surplus = self.versions.len().saturating_sub(KEPT_CONTEXTS);
        self.versions.drain(..surplus);
    }

    /// The version that counts. Empty if there is none.
    pub(crate) fn id(&self) -> &str {
        self.versions.last().map_or("", |last| last.id.as_str())
    }
}

/// Whether somebody wrote over a version that they did not know.
pub(crate) fn is_unseen(now: &str, over: Option<&str>) -> bool {
    !now.is_empty() && over.is_some_and(|over| over != now)
}

/// The same on every machine.
pub(crate) fn version_id(author: MachineId, sequence: u64) -> String {
    let [a, b, c, d, ..] = author.0;
    format!("{a:02x}{b:02x}{c:02x}{d:02x}-{sequence}")
}

/// The same in every room, since the text for all agents is in all of them.
pub(crate) fn global_id(entry: &ContextEntry) -> String {
    // Not all of it, since a later version may add to it.
    let parts = (&entry.text, &entry.by, &entry.machine, entry.at);
    let bytes = serde_json::to_vec(&parts).unwrap_or_default();
    blake3::hash(&bytes).to_hex()[..16].to_owned()
}
