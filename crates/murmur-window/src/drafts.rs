//! Keeps what the Human has written while the window is hidden, which ends its
//! process.

use std::{collections::HashMap, path::Path, path::PathBuf};

use murmur_core::Recipient;
use murmur_proto::EntryId;
use serde::{Deserialize, Serialize};

use crate::views::{
    choices,
    talk::{Draft, Talk},
};

/// The room is its ID. The file keeps the word from before 0.4.0, so that an older
/// version finds the drafts as well.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Kept {
    Message {
        #[serde(rename = "session")]
        room: String,
        to: Recipient,
        text: String,
        files: Vec<PathBuf>,
        ask_each: bool,
    },
    /// What was picked and written for the questions of a dialog.
    Answers {
        #[serde(rename = "session")]
        room: String,
        dialog: EntryId,
        answers: Vec<choices::Draft>,
    },
}

fn beside(preferences: &Path) -> PathBuf {
    preferences.with_file_name("drafts.json")
}

/// Replaces what was kept before, beside the window's settings.
pub fn keep<'a>(preferences: &Path, talks: impl Iterator<Item = (&'a String, &'a Talk)>) {
    let path = beside(preferences);
    let kept: Vec<_> = talks
        .flat_map(|(room, talk)| {
            let unsent = talk.drafts.iter();
            let unsent = unsent.filter(|(_, draft)| !draft.sending && !draft.is_empty());
            let messages = unsent.map(|(to, draft)| Kept::Message {
                room: room.clone(),
                to: to.clone(),
                // Of a message that is changed, what was there before stays.
                text: match &draft.edit {
                    Some(edit) => edit.before.clone(),
                    None => draft.text.clone(),
                },
                files: draft.files.clone(),
                ask_each: draft.ask_each,
            });
            let begun = talk.cards.drafts.iter();
            let begun = begun.filter(|(_, answers)| answers.iter().any(choices::Draft::is_touched));
            messages.chain(begun.map(|(dialog, answers)| Kept::Answers {
                room: room.clone(),
                dialog: *dialog,
                answers: answers.clone(),
            }))
        })
        .collect();
    let _ = std::fs::remove_file(&path);
    if !kept.is_empty() {
        // The window is closing, so there is nobody to tell if this fails.
        let _ = write(&path, &kept);
    }
}

/// Only for the Human to read.
pub fn write(path: &Path, kept: &impl Serialize) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    serde_json::to_writer(options.open(path)?, kept)?;
    Ok(())
}

/// Takes what was kept, by room.
pub fn take(preferences: &Path) -> HashMap<String, Talk> {
    let path = beside(preferences);
    let kept = std::fs::read(&path).unwrap_or_default();
    let _ = std::fs::remove_file(path);
    let kept: Vec<Kept> = serde_json::from_slice(&kept).unwrap_or_default();
    let mut talks: HashMap<String, Talk> = HashMap::new();
    for kept in kept {
        match kept {
            Kept::Message {
                room,
                to,
                text,
                files,
                ask_each,
            } => {
                let draft = Draft {
                    text,
                    files,
                    ask_each,
                    ..Draft::default()
                };
                talks.entry(room).or_default().drafts.insert(to, draft);
            }
            Kept::Answers {
                room,
                dialog,
                answers,
            } => {
                let cards = &mut talks.entry(room).or_default().cards;
                cards.drafts.insert(dialog, answers);
            }
        }
    }
    talks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Another version of murmur may read it.
    #[test]
    fn the_file_keeps_its_names() {
        let id = serde_json::to_string(&[1; 32]).unwrap();
        let kept = format!(
            r#"[{{"session":"2b","to":"docs@desk","text":"t","files":["/a"],"ask_each":true}},{{"session":"2b","dialog":{{"author":{id},"sequence":5}},"answers":[{{"options":[1],"own":true,"other":"o","noted":true,"notes":"n"}}]}}]"#
        );
        let read: Vec<Kept> = serde_json::from_str(&kept).unwrap();
        assert!(matches!(
            read[..],
            [Kept::Message { .. }, Kept::Answers { .. }]
        ));
        assert_eq!(serde_json::to_string(&read).unwrap(), kept);
    }

    #[test]
    fn unsent_text_is_there_again_once() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.json");
        let to: Recipient = "docs@laptop".parse().unwrap();
        let mut talk = Talk::default();
        let draft = talk.drafts.entry(to.clone()).or_default();
        draft.text = "half a sent".into();
        let room = "abc".to_owned();
        keep(&path, [(&room, &talk)].into_iter());
        let found = take(&path);
        assert_eq!(found[&room].drafts[&to].text, "half a sent");
        assert!(take(&path).is_empty());
        keep(&path, [(&room, &Talk::default())].into_iter());
        assert!(!beside(&path).exists());
    }
}
