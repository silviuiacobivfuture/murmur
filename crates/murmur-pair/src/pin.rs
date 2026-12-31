//! A short secret that shows a request comes from the Human.

use opaque_ke::argon2::Argon2;
use rand::{RngCore, rngs::OsRng};

use crate::{PairError, suite::stretcher};

pub(crate) const MIN_CHARS: usize = 4;
const SALT_LEN: usize = 16;
const HASH_LEN: usize = 32;

/// Slow by design. Run it on a blocking thread.
pub fn hash_pin(pin: &str) -> Result<Vec<u8>, PairError> {
    if pin.chars().count() < MIN_CHARS {
        return Err(PairError::PinTooShort { minimum: MIN_CHARS });
    }
    let mut stored = vec![0; SALT_LEN + HASH_LEN];
    let (salt, hash) = stored.split_at_mut(SALT_LEN);
    OsRng.fill_bytes(salt);
    derive(&stretcher()?, pin, salt, hash)?;
    Ok(stored)
}

/// Slow by design. Run it on a blocking thread.
pub fn check_pin(pin: &str, stored: &[u8]) -> Result<(), PairError> {
    let (salt, expected) = stored
        .split_at_checked(SALT_LEN)
        .ok_or(PairError::Internal)?;
    let mut actual = [0; HASH_LEN];
    derive(&stretcher()?, pin, salt, &mut actual)?;
    // Compares every byte, so the time taken reveals nothing.
    let differences = expected
        .iter()
        .zip(actual)
        .fold(0, |all, (a, b)| all | (a ^ b));
    if expected.len() == HASH_LEN && differences == 0 {
        Ok(())
    } else {
        Err(PairError::WrongPin)
    }
}

fn derive(argon2: &Argon2<'_>, pin: &str, salt: &[u8], out: &mut [u8]) -> Result<(), PairError> {
    argon2
        .hash_password_into(pin.as_bytes(), salt, out)
        .map_err(|_| PairError::Internal)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_right_pin_passes() {
        let stored = hash_pin("4071").unwrap();
        assert_eq!(check_pin("4071", &stored), Ok(()));
        for wrong in ["4070", "", "40710"] {
            assert_eq!(check_pin(wrong, &stored), Err(PairError::WrongPin));
        }
        assert_ne!(stored, hash_pin("4071").unwrap());
        assert_eq!(hash_pin("123"), Err(PairError::PinTooShort { minimum: 4 }));
        for damaged in [&[][..], &stored[..20]] {
            assert!(check_pin("4071", damaged).is_err());
        }
    }
}
