//! Keeps what the Human has written while the window is hidden, which ends its
//! process.

use std::{collections::HashMap, path::Path, path::PathBuf};

use murmur_core::Recipient;
use serde::{Deserialize, Serialize};

use crate::views::conversations::{Draft, Talk};

#[derive(Serialize, Deserialize)]
struct Kept {
    /// The ID of the session.
    session: String,
    to: Recipient,
    text: String,
    files: Vec<PathBuf>,
    ask_each: bool,
}

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("drafts.json")
}

/// Replaces what was kept before, beside the window's settings.
pub fn keep<'a>(preferences: &Path, talks: impl Iterator<Item = (&'a String, &'a Talk)>) {
    let path = beside(preferences);
    let kept: Vec<_> = talks
        .flat_map(|(session, talk)| {
            let unsent = talk.drafts.iter();
            let unsent = unsent.filter(|(_, draft)| !draft.sending && !draft.is_empty());
            unsent.map(|(to, draft)| Kept {
                session: session.clone(),
                to: to.clone(),
                text: draft.text.clone(),
                files: draft.files.clone(),
                ask_each: draft.ask_each,
            })
        })
        .collect();
    let _ = std::fs::remove_file(&path);
    if !kept.is_empty() {
        // The window is closing, so there is nobody to tell if this fails.
        let _ = write(&path, &kept);
    }
}

fn write(path: &Path, kept: &[Kept]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    serde_json::to_writer(options.open(path)?, kept)?;
    Ok(())
}

/// Takes what was kept, by session.
pub fn take(preferences: &Path) -> HashMap<String, Talk> {
    let path = beside(preferences);
    let kept = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_file(path);
    let kept: Vec<Kept> = serde_json::from_slice(&kept).unwrap_or_default();
    let mut talks: HashMap<String, Talk> = HashMap::new();
    for kept in kept {
        let draft = Draft {
            text: kept.text,
            files: kept.files,
            ask_each: kept.ask_each,
            ..Draft::default()
        };
        let talk = talks.entry(kept.session).or_default();
        talk.drafts.insert(kept.to, draft);
    }
    talks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unsent_text_is_there_again_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let to: Recipient = "docs@laptop".parse().unwrap();
        let mut talk = Talk::default();
        let draft = talk.drafts.entry(to.clone()).or_default();
        draft.text = "half a sent".into();
        let session = "abc".to_owned();
        keep(&path, [(&session, &talk)].into_iter());
        let found = take(&path);
        assert_eq!(found[&session].drafts[&to].text, "half a sent");
        assert!(take(&path).is_empty());
        keep(&path, [(&session, &Talk::default())].into_iter());
        assert!(!beside(&path).exists());
    }
}
