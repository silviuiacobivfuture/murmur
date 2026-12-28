//! The single-use code that pairs one phone, and other random secrets.

use std::{
    sync::{Mutex, PoisonError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use tokio::time::Instant;

use crate::WebError;

const LIFETIME: Duration = Duration::from_secs(5 * 60);

struct Code {
    hash: blake3::Hash,
    /// Both clocks must agree that it is still valid: the monotonic one can
    /// stop during sleep, and the wall clock can be set back.
    until: Instant,
    until_wall: SystemTime,
}

/// Holds at most one code. A new one replaces it.
#[derive(Default)]
pub(crate) struct Codes(Mutex<Option<Code>>);

impl Codes {
    /// Returns the code and when it expires, in Unix milliseconds.
    pub fn issue(&self) -> Result<(String, u64), WebError> {
        let secret = random_hex::<16>()?;
        let until_wall = SystemTime::now() + LIFETIME;
        *self.lock() = Some(Code {
            hash: hash(&secret),
            until: Instant::now() + LIFETIME,
            until_wall,
        });
        Ok((secret, unix_millis(until_wall)))
    }

    /// Uses up the code if it is the right one. A wrong guess leaves it valid,
    /// so that guessing cannot stop the owner from pairing.
    pub fn redeem(&self, secret: &str) -> Result<(), WebError> {
        let mut current = self.lock();
        let valid = current.as_ref().is_some_and(|code| {
            // Comparing two `blake3::Hash` values takes constant time.
            code.hash == hash(secret)
                && Instant::now() < code.until
                && SystemTime::now() < code.until_wall
        });
        if !valid {
            return Err(WebError::BadCode);
        }
        *current = None;
        Ok(())
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Option<Code>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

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

    #[tokio::test(start_paused = true)]
    async fn codes_work_once_and_only_in_time() {
        let codes = Codes::default();
        let (code, _) = codes.issue().unwrap();
        assert_eq!(code.len(), 32);
        assert_eq!(codes.redeem("guess"), Err(WebError::BadCode));
        assert_eq!(codes.redeem(&code), Ok(()));
        assert_eq!(codes.redeem(&code), Err(WebError::BadCode));

        let (replaced, _) = codes.issue().unwrap();
        let (code, _) = codes.issue().unwrap();
        assert_eq!(codes.redeem(&replaced), Err(WebError::BadCode));
        tokio::time::advance(LIFETIME).await;
        assert_eq!(codes.redeem(&code), Err(WebError::BadCode));
    }
}
