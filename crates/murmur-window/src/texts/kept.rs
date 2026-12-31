//! Keeps the texts that are not saved while the window is hidden, which ends its
//! process. They have a file of their own: an older version could not read them
//! among the messages, and would then lose those too.

use std::path::{Path, PathBuf};

use murmur_proto::ContextOf;
use serde::{Deserialize, Serialize};

use super::{Doc, Texts, name};
use crate::drafts;

#[derive(Serialize, Deserialize)]
struct Kept {
    /// The ID of the room.
    room: String,
    of: ContextOf,
    text: String,
    /// The version that it began with.
    over: String,
}

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("texts.json")
}

impl Texts {
    pub fn keep(&self, preferences: &Path) {
        let path = beside(preferences);
        let unsaved = self.docs.iter().filter(|(_, doc)| doc.is_unsaved());
        let kept: Vec<_> = unsaved
            .map(|((room, _), doc)| Kept {
                room: room.clone(),
                of: doc.of.clone(),
                text: doc.shown().to_owned(),
                over: doc.over.clone(),
            })
            .collect();
        let _ = std::fs::remove_file(&path);
        if !kept.is_empty() {
            // The window is closing, so there is nobody to tell if this fails.
            let _ = drafts::write(&path, &kept);
        }
    }

    pub fn take(preferences: &Path) -> Self {
        let path = beside(preferences);
        let kept = std::fs::read(&path).unwrap_or_default();
        let _ = std::fs::remove_file(path);
        let kept: Vec<Kept> = serde_json::from_slice(&kept).unwrap_or_default();
        let mut texts = Self::default();
        for one in kept {
            let key = (one.room, name(&one.of));
            let mut doc = Doc::new(one.of);
            (doc.draft, doc.over) = (Some(one.text), one.over);
            texts.docs.insert(key, doc);
        }
        texts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_that_is_not_saved_is_there_again_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let mut texts = Texts::default();
        texts.doc("2b").edit("half a rule".into());
        texts.of = ContextOf::Room;
        texts.doc("2b");
        texts.keep(&path);
        let mut found = Texts::take(&path);
        assert_eq!(found.doc("2b").shown(), "half a rule");
        assert_eq!(found.docs.len(), 1);
        assert!(Texts::take(&path).docs.is_empty());
    }
}
