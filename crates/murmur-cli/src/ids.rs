//! Short IDs that people can type, for messages, clips and files.

use murmur_core::MachineId;
use murmur_proto::{Attachment, EntryId, Event, Item};

use crate::{CliError, json::hex};

/// Enough to tell a personal set of machines apart. Longer forms also work.
pub fn short(id: EntryId) -> String {
    format!("{}-{}", hex(&id.author.0[..3]), id.sequence)
}

pub fn short_hash(hash: &[u8; 32]) -> String {
    hex(&hash[..4])
}

/// Whether what the Human typed names this entry.
pub fn matches(typed: &str, id: EntryId) -> bool {
    typed.rsplit_once('-').is_some_and(|(author, sequence)| {
        is_prefix(author, &id.author.0) && sequence.parse() == Ok(id.sequence)
    })
}

pub fn is_prefix(typed: &str, bytes: &[u8]) -> bool {
    !typed.is_empty() && hex(bytes).starts_with(&typed.to_ascii_lowercase())
}

/// A complete ID, as printed by `--json`.
pub fn parse_full(typed: &str) -> Option<EntryId> {
    let (author, sequence) = typed.rsplit_once('-')?;
    if author.len() != 64 || !author.is_ascii() {
        return None;
    }
    let mut key = [0; 32];
    for (index, byte) in key.iter_mut().enumerate() {
        *byte = u8::from_str_radix(author.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(EntryId {
        author: MachineId(key),
        sequence: sequence.parse().ok()?,
    })
}

/// The single entry that was meant.
pub fn pick<'a>(typed: &str, items: &'a [Item], list: &'static str) -> Result<&'a Item, CliError> {
    let mut found = items.iter().filter(|item| matches(typed, item.id));
    match (found.next(), found.next()) {
        (Some(item), None) => Ok(item),
        (Some(_), Some(_)) => Err(CliError::AmbiguousItem(typed.into())),
        (None, _) => Err(CliError::UnknownItem {
            id: typed.into(),
            list,
        }),
    }
}

pub fn attachments(event: &Event) -> &[Attachment] {
    match event {
        Event::Message(message) => &message.attachments,
        Event::ClipFiles(files) => files,
        _ => &[],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_full_forms_name_the_same_entry() {
        let id = EntryId {
            author: MachineId([0xa1; 32]),
            sequence: 12,
        };
        let full = format!("{}-12", "a1".repeat(32));
        assert_eq!(short(id), "a1a1a1-12");
        for typed in ["a1a1a1-12", "A1-12", &full] {
            assert!(matches(typed, id), "{typed}");
        }
        for typed in ["", "-12", "a1a1a1", "a1a1a1-1", "b1-12", "a1-"] {
            assert!(!matches(typed, id), "{typed}");
        }
        assert_eq!(parse_full(&full), Some(id));
        assert_eq!(parse_full("a1a1a1-12"), None);
    }
}
