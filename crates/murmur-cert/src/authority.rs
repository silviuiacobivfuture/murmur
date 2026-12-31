//! A certificate authority that exists for a moment.

use std::collections::BTreeSet;

use aws_lc_rs::{
    digest::{SHA256, digest},
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair},
};
use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, CidrSubnet, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, KeyUsagePurpose, NameConstraints,
    PKCS_ECDSA_P256_SHA256, PublicKeyData, SanType, SignatureAlgorithm, SigningKey,
};
use time::{Duration, OffsetDateTime};

use crate::{CertError, Place, is_public_key, key::Public};

/// How long certificates last. iPhones refuse more than 825.
pub const DAYS: i64 = 820;
/// Without any name in the limit, all names would be allowed.
pub(crate) const NO_NAME: &str = "murmur.invalid";

/// The key of an authority. It has no way out of here, not even as bytes for this
/// program. `aws-lc` overwrites its memory with zeros when it is dropped.
struct Fleeting(EcdsaKeyPair);

impl PublicKeyData for Fleeting {
    fn der_bytes(&self) -> &[u8] {
        self.0.public_key().as_ref()
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        &PKCS_ECDSA_P256_SHA256
    }
}

impl SigningKey for Fleeting {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        let signature = self.0.sign(&SystemRandom::new(), message);
        let signature = signature.map_err(|_| rcgen::Error::RemoteKeyError)?;
        Ok(signature.as_ref().to_vec())
    }
}

/// Signs certificates that count only for the places it was made for.
pub struct Authority {
    issuer: CertifiedIssuer<'static, Fleeting>,
    until: OffsetDateTime,
}

impl Authority {
    pub fn new(places: &[Place]) -> Result<Self, CertError> {
        let key = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_ASN1_SIGNING);
        let key = Fleeting(key.map_err(CertError::new)?);
        let (from, until) = dates();
        // Phones list authorities by name, and there can be several.
        let mark = digest(&SHA256, key.der_bytes());
        let mark: String = mark.as_ref()[..3]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let mut params = params(&format!("murmur {} {mark}", from.date()), (from, until));
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.name_constraints = Some(limit(places));
        Ok(Self {
            issuer: CertifiedIssuer::self_signed(params, key)?,
            until,
        })
    }

    /// As DER, which is also what an Android phone installs.
    pub fn certificate(&self) -> Vec<u8> {
        self.issuer.der().to_vec()
    }

    /// Signs for a machine that has the other half of the key. Nothing here
    /// compares the places with the limit, since everybody who checks the certificate
    /// does. `issue` signs only within it.
    pub fn sign(&self, public: &[u8], places: &[Place]) -> Result<Vec<u8>, CertError> {
        if !is_public_key(public) {
            return Err(CertError::new("this is not a public key"));
        }
        let from = self.until - Duration::days(DAYS);
        let mut params = params("murmur page", (from, self.until));
        for place in places {
            let names = &mut params.subject_alt_names;
            names.push(SanType::IpAddress(place.address));
            if let Some(name) = &place.name {
                names.push(SanType::DnsName(name.as_str().try_into()?));
            }
        }
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        params.use_authority_key_identifier_extension = true;
        let certificate = params.signed_by(&Public(public), &self.issuer)?;
        Ok(certificate.der().to_vec())
    }
}

/// What an authority left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issued {
    /// The certificate of the authority, which phones have to know.
    pub authority: Vec<u8>,
    /// One for each machine, in the order in which they were asked for.
    pub certificates: Vec<Vec<u8>>,
    /// When all of them end, in Unix seconds.
    pub until: u64,
}

/// Makes an authority for exactly these machines, lets it sign for each of them,
/// and destroys its key. Each is the public half of a key and its place.
pub fn issue(asked: &[(Vec<u8>, Place)]) -> Result<Issued, CertError> {
    let places: Vec<_> = asked.iter().map(|(_, place)| place.clone()).collect();
    let authority = Authority::new(&places)?;
    let sign =
        |(public, place): &(Vec<u8>, Place)| authority.sign(public, std::slice::from_ref(place));
    Ok(Issued {
        certificates: asked.iter().map(sign).collect::<Result<_, _>>()?,
        authority: authority.certificate(),
        until: authority.until.unix_timestamp().unsigned_abs(),
    })
}

/// Exactly these addresses and names. `rcgen` marks it as critical, so whoever does
/// not understand it must refuse the authority.
fn limit(places: &[Place]) -> NameConstraints {
    let addresses: BTreeSet<_> = places.iter().map(|place| place.address).collect();
    let mut names: BTreeSet<_> = places.iter().filter_map(|p| p.name.as_deref()).collect();
    if names.is_empty() {
        names.insert(NO_NAME);
    }
    let addresses = addresses.into_iter().map(|address| {
        let prefix = if address.is_ipv4() { 32 } else { 128 };
        GeneralSubtree::IpAddress(CidrSubnet::from_addr_prefix(address, prefix))
    });
    let names = names.into_iter().map(|n| GeneralSubtree::DnsName(n.into()));
    NameConstraints {
        permitted_subtrees: addresses.chain(names).collect(),
        excluded_subtrees: Vec::new(),
    }
}

fn dates() -> (OffsetDateTime, OffsetDateTime) {
    // Clocks differ.
    let from = OffsetDateTime::now_utc() - Duration::days(1);
    (from, from + Duration::days(DAYS))
}

fn params(title: &str, (from, until): (OffsetDateTime, OffsetDateTime)) -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut name = DistinguishedName::new();
    name.push(DnType::CommonName, title);
    params.distinguished_name = name;
    params.not_before = from;
    params.not_after = until;
    params
}
