//! The key of a backup, made from a password of its own.

use zeroize::Zeroizing;

use crate::{MIN_PASSWORD_CHARS, PairError, suite::stretcher};

/// Slow by design. Run it on a blocking thread.
pub fn backup_key(password: &str, seed: &[u8; 16]) -> Result<Zeroizing<[u8; 32]>, PairError> {
    let mut key = Zeroizing::new([0; 32]);
    stretcher()?
        .hash_password_into(password.as_bytes(), seed, key.as_mut())
        .map_err(|_| PairError::Internal)?;
    Ok(key)
}

/// For a new backup. Whoever has the file can guess without a limit.
pub fn check_backup_password(password: &str) -> Result<(), PairError> {
    match password.chars().count() < MIN_PASSWORD_CHARS {
        true => Err(PairError::PasswordTooShort {
            minimum: MIN_PASSWORD_CHARS,
        }),
        false => Ok(()),
    }
}
