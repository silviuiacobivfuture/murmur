//! Authenticated encryption of stored values.

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};

use crate::StoreError;

pub(crate) const NONCE_LEN: usize = 24;
const TAG_LEN: usize = 16;

pub(crate) struct Sealer(XChaCha20Poly1305);

impl Sealer {
    /// Bytes added to each sealed value.
    pub(crate) const OVERHEAD: usize = NONCE_LEN + TAG_LEN;

    pub(crate) fn new(key: &[u8; 32]) -> Self {
        Self(XChaCha20Poly1305::new(key.into()))
    }

    /// The same key once more, for somebody who reads beside the store.
    pub(crate) fn again(&self) -> Self {
        Self(self.0.clone())
    }

    /// `place` names where the value is stored, so a value moved elsewhere in
    /// the file no longer opens.
    pub(crate) fn seal(&self, place: &[u8], value: &[u8]) -> Result<Vec<u8>, StoreError> {
        let mut nonce = [0; NONCE_LEN];
        getrandom::fill(&mut nonce).map_err(|error| StoreError::Io(error.to_string()))?;
        let payload = Payload {
            msg: value,
            aad: place,
        };
        let sealed = self
            .0
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| StoreError::Io("encryption failed".into()))?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub(crate) fn open(&self, place: &[u8], sealed: &[u8]) -> Result<Vec<u8>, StoreError> {
        let damaged = || StoreError::Damaged("a stored value failed its integrity check".into());
        let (nonce, sealed) = sealed
            .split_first_chunk::<NONCE_LEN>()
            .ok_or_else(damaged)?;
        let payload = Payload {
            msg: sealed,
            aad: place,
        };
        self.0
            .decrypt(&XNonce::from(*nonce), payload)
            .map_err(|_| damaged())
    }
}
