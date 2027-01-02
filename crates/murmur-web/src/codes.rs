//! Random secrets, and their hashes.

use std::time::{SystemTime, UNIX_EPOCH};

use crate::WebError;

/// Fast hashing is enough because every secret here is long and random.
pub(crate) fn hash(secret: &str) -> blake3::Hash {
    blake3::hash(secret.as_bytes())
}

pub(crate) fn random_hex<const BYTES: usize>() -> Result<String, WebError> {
    let mut bytes = [0; BYTES];
    getrandom::fill(&mut bytes).map_err(|error| WebError::Io(error.to_string()))?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Reads exactly this many bytes, written in lower case.
pub(crate) fn unhex<const BYTES: usize>(text: &str) -> Option<[u8; BYTES]> {
    let digit = |byte: &u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let digits: Vec<u8> = text.as_bytes().iter().map(digit).collect::<Option<_>>()?;
    let bytes = digits.chunks(2).map(|pair| match pair {
        [high, low] => Some(high << 4 | low),
        _ => None,
    });
    bytes.collect::<Option<Vec<u8>>>()?.try_into().ok()
}

pub(crate) fn unix_millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis().try_into().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_read_as_they_are_written() {
        assert_eq!(unhex::<2>("0aff"), Some([10, 255]));
        for wrong in ["", "0a", "0afff", "0aff00", "0AFF", "0ag0", "0a\u{e9}"] {
            assert_eq!(unhex::<2>(wrong), None, "{wrong}");
        }
    }
}
