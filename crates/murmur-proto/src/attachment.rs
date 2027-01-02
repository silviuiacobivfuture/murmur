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
    /// The type of a text that was copied with other things. Its name is its first line. To an
    /// older murmur it is a text file.
    pub const TEXT: &str = "text/x-murmur-clip";

    pub fn is_folder(&self) -> bool {
        self.media_type == Self::FOLDER
    }

    pub fn is_text(&self) -> bool {
        self.media_type == Self::TEXT
    }

    /// The name without the ending that a text got for an older murmur.
    pub fn title(&self) -> &str {
        match self.is_text() {
            true => self.name.strip_suffix(".txt").unwrap_or(&self.name),
            false => &self.name,
        }
    }

    /// Such as "3 texts and 2 files".
    pub fn counted(all: &[Self]) -> String {
        let texts = all.iter().filter(|one| one.is_text()).count();
        let words = [(texts, "text"), (all.len() - texts, "file")];
        let words = words.into_iter().filter(|(count, _)| *count > 0);
        let words = words.map(|(count, word)| match count {
            1 => format!("1 {word}"),
            _ => format!("{count} {word}s"),
        });
        words.collect::<Vec<_>>().join(" and ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_collection_says_how_many_of_each() {
        let one = |media_type: &str, name: &str| Attachment {
            hash: [1; 32],
            size: 1,
            name: name.into(),
            media_type: media_type.into(),
        };
        let text = one(Attachment::TEXT, "a word.txt");
        let file = one("text/plain", "plan.txt");
        assert_eq!((text.title(), file.title()), ("a word", "plan.txt"));
        let all = [text.clone(), text, file.clone()];
        assert_eq!(Attachment::counted(&all), "2 texts and 1 file");
        assert_eq!(Attachment::counted(&[file.clone(), file]), "2 files");
        assert_eq!(Attachment::counted(&[]), "");
    }
}
