//! What a machine looks at before it uses a certificate that another one signed.

use std::{sync::Arc, time::Duration};

use rustls::{
    RootCertStore,
    client::{WebPkiServerVerifier, danger::ServerCertVerifier},
    crypto::aws_lc_rs::{default_provider, sign::any_ecdsa_type},
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    sign::CertifiedKey,
};

use crate::{CertError, Key, Place, limit::is_narrow};

/// Why an authority is not good enough.
pub(crate) type Refused = &'static str;

/// Fails unless a phone that knows the authority would open the page at this
/// address at this time, given in Unix seconds. The authority must have a narrow
/// limit, and the certificate must be for this very key. The name of `place` is that
/// which this machine knows of itself.
pub fn is_good(
    authority: &[u8],
    certificate: &[u8],
    key: &Key,
    place: &Place,
    at: u64,
) -> Result<(), CertError> {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(authority))?;
    for root in &roots.roots {
        let limit = root.name_constraints.as_ref();
        let limit = limit.ok_or("it counts for every address");
        let narrow = limit.and_then(|limit| is_narrow(limit, place.name.as_deref()));
        narrow.map_err(|why| CertError::new(format!("the authority is refused: {why}")))?;
    }
    let provider = Arc::new(default_provider());
    let verifier = WebPkiServerVerifier::builder_with_provider(roots.into(), provider);
    let verifier = verifier.build().map_err(CertError::new)?;
    let certificate = CertificateDer::from(certificate.to_vec());
    let host = ServerName::from(place.address);
    let at = UnixTime::since_unix_epoch(Duration::from_secs(at));
    verifier.verify_server_cert(&certificate, &[], &host, &[], at)?;

    let secret = key.secret()?;
    let signer = any_ecdsa_type(&PrivatePkcs8KeyDer::from(secret.as_slice()).into())?;
    CertifiedKey::new(vec![certificate], signer).keys_match()?;
    Ok(())
}
