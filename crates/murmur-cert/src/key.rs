//! The key of one machine for its page.

use aws_lc_rs::signature::{
    ECDSA_P256_SHA256_ASN1, ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair, ParsedPublicKey,
};
use rcgen::{PKCS_ECDSA_P256_SHA256, PublicKeyData, SignatureAlgorithm};
use zeroize::Zeroizing;

use crate::CertError;

/// A P-256 key. Only its public half is sent anywhere.
pub struct Key(EcdsaKeyPair);

impl Key {
    pub fn new() -> Result<Self, CertError> {
        let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING);
        pair.map(Self).map_err(CertError::new)
    }

    /// Reads what `secret` gave.
    pub fn read(secret: &[u8]) -> Result<Self, CertError> {
        let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, secret);
        pair.map(Self).map_err(CertError::new)
    }

    /// All of it, as PKCS #8, to be kept on this machine.
    pub fn secret(&self) -> Result<Zeroizing<Vec<u8>>, CertError> {
        let document = self.0.to_pkcs8v1().map_err(CertError::new)?;
        Ok(Zeroizing::new(document.as_ref().to_vec()))
    }

    /// The public half, as an uncompressed point.
    pub fn public(&self) -> Vec<u8> {
        self.0.public_key().as_ref().to_vec()
    }
}

/// Whether these bytes, from another machine, are the public half of a key.
pub fn is_public_key(bytes: &[u8]) -> bool {
    // The one form that `Key::public` has.
    bytes.len() == 65
        && bytes[0] == 4
        && ParsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, bytes).is_ok()
}

/// The public half of another machine's key.
pub(crate) struct Public<'a>(pub(crate) &'a [u8]);

impl PublicKeyData for Public<'_> {
    fn der_bytes(&self) -> &[u8] {
        self.0
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        &PKCS_ECDSA_P256_SHA256
    }
}
