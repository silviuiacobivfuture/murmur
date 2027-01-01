//! Turns bytes into text, and says whether the text is all that they were.

use crate::limits::MAX_TEXT;

pub(crate) struct Read {
    pub text: String,
    /// There is more in the file.
    pub cut: bool,
    /// Writing the text gives the same file again.
    pub exact: bool,
}

/// Whether bytes look like a text in a usual encoding.
pub(crate) fn is_text(head: &[u8]) -> bool {
    if is_wide(head) {
        return true;
    }
    // Codes for the terminal, tabs and line ends are usual in logs.
    let is_odd = |byte: &&u8| matches!(byte, 0..=6 | 14..=26 | 28..=31);
    !head.contains(&0) && head.iter().filter(is_odd).count() * 50 <= head.len()
}

fn is_wide(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff")
}

/// `more` says that the bytes are only the start of the file.
pub(crate) fn read(bytes: &[u8], more: bool) -> Read {
    let cut = more || bytes.len() > MAX_TEXT;
    let bytes = &bytes[..bytes.len().min(MAX_TEXT)];
    if is_wide(bytes) {
        let is_little = bytes.starts_with(b"\xff\xfe");
        let (pairs, _) = bytes[2..].as_chunks::<2>();
        let pairs = pairs.iter().map(|pair| match is_little {
            true => u16::from_le_bytes(*pair),
            false => u16::from_be_bytes(*pair),
        });
        let text = char::decode_utf16(pairs);
        let text = text
            .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        return Read {
            text,
            cut,
            exact: false,
        };
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(text) => Some(text),
        // The end went through the middle of a sign.
        Err(error) if cut && error.error_len().is_none() => {
            std::str::from_utf8(&bytes[..error.valid_up_to()]).ok()
        }
        Err(_) => None,
    };
    match text {
        Some(text) => Read {
            text: text.strip_prefix('\u{feff}').unwrap_or(text).to_owned(),
            cut,
            exact: !cut && !text.starts_with('\u{feff}'),
        },
        // The old encoding of western Europe, where each byte is a sign.
        None => Read {
            text: bytes.iter().map(|byte| char::from(*byte)).collect(),
            cut,
            exact: false,
        },
    }
}

/// Shortens a text that grew while it was made. Returns whether it did.
pub(crate) fn shorten(text: &mut String) -> bool {
    let is_long = text.len() > MAX_TEXT;
    if is_long {
        text.truncate(text.floor_char_boundary(MAX_TEXT));
    }
    is_long
}
