//! A machine's Ed25519 key, in the forms TLS needs.

use std::sync::Arc;

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use murmur_core::MachineId;
use rustls::{
    SignatureScheme,
    crypto::aws_lc_rs::sign::any_eddsa_type,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
    sign::CertifiedKey,
};
use zeroize::Zeroizing;

use crate::NetError;

/// DER wrapping for a 32-byte Ed25519 seed (RFC 8410).
const PKCS8_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];
/// DER wrapping for a 32-byte Ed25519 public key (RFC 8410).
const SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

#[derive(Clone)]
pub struct MachineKey {
    id: MachineId,
    certified: Arc<CertifiedKey>,
}

impl MachineKey {
    /// The seed must come from a secure random source.
    pub fn from_seed(seed: &[u8; 32]) -> Result<Self, NetError> {
        let der = Zeroizing::new([PKCS8_PREFIX.as_slice(), seed].concat());
        let signer = any_eddsa_type(&PrivatePkcs8KeyDer::from(der.as_slice()))
            .map_err(|_| NetError::InvalidKey)?;
        let spki = signer.public_key().ok_or(NetError::InvalidKey)?;
        let id = machine_id(&spki).ok_or(NetError::InvalidKey)?;
        let certificate = CertificateDer::from(spki.to_vec());
        Ok(Self {
            id,
            certified: Arc::new(CertifiedKey::new(vec![certificate], signer)),
        })
    }

    pub fn id(&self) -> MachineId {
        self.id
    }

    pub fn sign(&self, message: &[u8]) -> Result<[u8; 64], NetError> {
        self.certified
            .key
            .choose_scheme(&[SignatureScheme::ED25519])
            .and_then(|signer| signer.sign(message).ok())
            .and_then(|signature| signature.try_into().ok())
            .ok_or(NetError::InvalidKey)
    }

    pub(crate) fn certified(&self) -> Arc<CertifiedKey> {
        self.certified.clone()
    }
}

/// Checks that `machine` signed `message`.
pub fn verify_signature(machine: MachineId, message: &[u8], signature: &[u8; 64]) -> bool {
    UnparsedPublicKey::new(&ED25519, machine.0)
        .verify(message, signature)
        .is_ok()
}

/// Reads the machine ID from a raw public key. Only Ed25519 is accepted.
pub(crate) fn machine_id(spki: &[u8]) -> Option<MachineId> {
    let key = spki.strip_prefix(&SPKI_PREFIX)?;
    key.try_into().ok().map(MachineId)
}
