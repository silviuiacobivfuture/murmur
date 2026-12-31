//! A certificate authority that exists for a moment. It signs what the trial needs,
//! and its key is gone before anything is written.

use std::net::IpAddr;

use aws_lc_rs::digest::{SHA256, digest};
use base64::{Engine, engine::general_purpose::STANDARD};
use rcgen::{
    BasicConstraints, CertificateParams, CertifiedIssuer, CidrSubnet, DistinguishedName, DnType,
    ExtendedKeyUsagePurpose, GeneralSubtree, IsCa, KeyPair, KeyUsagePurpose, NameConstraints,
    SanType,
};
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};

use crate::{Fallible, push};

/// iPhones refuse more than 825.
const DAYS: i64 = 820;
/// Only for documentation, so nothing is there.
const FOREIGN: &str = "203.0.113.7";
/// Without any name in the limit, all names would be allowed.
const NO_NAME: &str = "murmur.invalid";
const TITLE: &str = "murmur trial";

/// What a restart needs. Everything is base64 of DER.
#[derive(Serialize, Deserialize)]
pub struct Trial {
    pub address: IpAddr,
    pub name: Option<String>,
    pub ca: String,
    pub inside: Signed,
    /// Also valid for an address that the authority must not sign for.
    pub outside: Signed,
    /// Signs what is sent to the push services.
    pub push_key: String,
}

#[derive(Serialize, Deserialize)]
pub struct Signed {
    pub certificate: String,
    pub key: String,
}

impl Trial {
    pub fn new(address: IpAddr, name: Option<&str>) -> Fallible<Self> {
        let name = name.map(|name| name.trim_end_matches('.').to_ascii_lowercase());
        let prefix = if address.is_ipv4() { 32 } else { 128 };
        let mut params = params(TITLE);
        params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        params.name_constraints = Some(NameConstraints {
            permitted_subtrees: vec![
                GeneralSubtree::IpAddress(CidrSubnet::from_addr_prefix(address, prefix)),
                GeneralSubtree::DnsName(name.clone().unwrap_or_else(|| NO_NAME.into())),
            ],
            excluded_subtrees: Vec::new(),
        });
        let authority = CertifiedIssuer::self_signed(params, KeyPair::generate()?)?;

        let mut names = vec![SanType::IpAddress(address)];
        if let Some(name) = &name {
            names.push(SanType::DnsName(name.as_str().try_into()?));
        }
        let inside = sign(&authority, names.clone())?;
        names.push(SanType::IpAddress(FOREIGN.parse()?));
        Ok(Self {
            address,
            name,
            ca: STANDARD.encode(authority.der()),
            inside,
            outside: sign(&authority, names)?,
            push_key: STANDARD.encode(push::new_key()?),
        })
    }

    pub fn ca(&self) -> Fallible<Vec<u8>> {
        Ok(STANDARD.decode(&self.ca)?)
    }

    /// As phones and `openssl` show it.
    pub fn fingerprint(&self) -> Fallible<String> {
        let hash = digest(&SHA256, &self.ca()?);
        let pairs: Vec<_> = hash.as_ref().iter().map(|b| format!("{b:02X}")).collect();
        let lines: Vec<_> = pairs.chunks(8).map(|line| line.join(" ")).collect();
        Ok(lines.join("\n"))
    }

    /// The profile that an iPhone installs.
    pub fn profile(&self) -> Fallible<String> {
        let hash = digest(&SHA256, &self.ca()?);
        let uuid = |skip: usize| {
            let hex: String = hash.as_ref()[skip..skip + 16]
                .iter()
                .map(|b| format!("{b:02X}"))
                .collect();
            let parts = [
                &hex[..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..],
            ];
            parts.join("-")
        };
        Ok(include_str!("page/trial.mobileconfig")
            .replace("{{ca}}", &self.ca)
            .replace("{{inner}}", &uuid(0))
            .replace("{{outer}}", &uuid(16)))
    }
}

fn params(title: &str) -> CertificateParams {
    let mut params = CertificateParams::default();
    let mut name = DistinguishedName::new();
    name.push(DnType::CommonName, title);
    params.distinguished_name = name;
    // Clocks differ.
    params.not_before = OffsetDateTime::now_utc() - Duration::days(1);
    params.not_after = params.not_before + Duration::days(DAYS);
    params
}

fn sign(authority: &CertifiedIssuer<'_, KeyPair>, names: Vec<SanType>) -> Fallible<Signed> {
    let key = KeyPair::generate()?;
    let mut params = params("murmur trial page");
    params.subject_alt_names = names;
    params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    params.use_authority_key_identifier_extension = true;
    let certificate = params.signed_by(&key, authority)?;
    Ok(Signed {
        certificate: STANDARD.encode(certificate.der()),
        key: STANDARD.encode(key.serialized_der()),
    })
}
