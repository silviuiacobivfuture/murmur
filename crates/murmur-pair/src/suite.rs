//! The fixed set of primitives. Changing any of them breaks stored verifiers.

use opaque_ke::{
    CipherSuite, Ristretto255, TripleDh,
    argon2::{Algorithm, Argon2, Params, Version},
};

use crate::PairError;

pub struct Suite;

impl CipherSuite for Suite {
    type OprfCs = Ristretto255;
    type KeyExchange = TripleDh<Ristretto255, sha2::Sha512>;
    type Ksf = Argon2<'static>;
}

const MEMORY_KIB: u32 = 64 * 1024;
const PASSES: u32 = 3;
const LANES: u32 = 1;

pub fn stretcher() -> Result<Argon2<'static>, PairError> {
    let params = Params::new(MEMORY_KIB, PASSES, LANES, None).map_err(|_| PairError::Internal)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}
