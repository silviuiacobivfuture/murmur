//! What a release says about itself. Nothing here is believed before the
//! signature is checked.

use minisign_verify::{PublicKey, Signature};
use semver::Version;

use crate::UpdateError;

pub(crate) const SUMS: &str = "SHA256SUMS";
/// What is new, as plain text. A release may lack it.
pub(crate) const NOTES: &str = "NOTES.txt";
pub(crate) const SIGNATURE: &str = "SHA256SUMS.minisig";

pub(crate) fn parse_version(text: &str) -> Result<Version, UpdateError> {
    let text = text.trim();
    Version::parse(text.strip_prefix('v').unwrap_or(text))
        .map_err(|_| UpdateError::InvalidVersion(crate::error::clean(text)))
}

/// Accepts the key alone, or the two lines of a minisign.pub file.
pub(crate) fn parse_key(text: &str) -> Result<PublicKey, UpdateError> {
    let key = text.trim().lines().last().unwrap_or_default().trim();
    if key.is_empty() {
        return Err(UpdateError::NotConfigured("the public key of the releases"));
    }
    PublicKey::from_base64(key)
        .map_err(|_| UpdateError::NotConfigured("a usable public key for the releases"))
}

pub(crate) struct Signed {
    signature: Signature,
    /// Taken from the signed comment, but not verified yet.
    pub claimed: Version,
}

impl Signed {
    pub fn parse(bytes: &[u8]) -> Result<Self, UpdateError> {
        let signature = std::str::from_utf8(bytes)
            .ok()
            .and_then(|text| Signature::decode(text).ok())
            .ok_or_else(|| UpdateError::Signature("the signature file is damaged".into()))?;
        let claimed = signature
            .trusted_comment()
            .strip_prefix("murmur v")
            .and_then(|version| Version::parse(version).ok())
            .ok_or_else(|| {
                UpdateError::Malformed("its signature does not name a murmur version".into())
            })?;
        Ok(Self { signature, claimed })
    }

    /// The signature covers the checksums and the comment with the version.
    pub fn verify(self, key: &PublicKey, sums: &[u8]) -> Result<Version, UpdateError> {
        key.verify(sums, &self.signature, false).map_err(|error| {
            UpdateError::Signature(format!("the signature check failed: {error}"))
        })?;
        Ok(self.claimed)
    }
}

/// The checksum of `file`, as lowercase hexadecimal.
pub(crate) fn checksum(sums: &[u8], file: &str) -> Result<String, UpdateError> {
    let text = std::str::from_utf8(sums)
        .map_err(|_| UpdateError::Malformed("its checksums are not text".into()))?;
    let mut found = text.lines().filter_map(|line| {
        let (sum, name) = line.split_once(' ')?;
        // sha256sum marks text files with a space and binary files with a star.
        let name = name.strip_prefix([' ', '*']).unwrap_or(name);
        (name == file).then_some(sum)
    });
    let sum = found.next().ok_or(UpdateError::NoBuild)?;
    if found.next().is_some() || sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(UpdateError::Malformed(format!(
            "its checksum for {file} is not usable"
        )));
    }
    Ok(sum.to_lowercase())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_exactly_one_checksum() {
        let sum = "AB".repeat(32);
        let both = format!("{sum}  a.zip\n{sum} *b.zip\n");
        assert_eq!(checksum(both.as_bytes(), "a.zip"), Ok(sum.to_lowercase()));
        assert_eq!(checksum(both.as_bytes(), "b.zip"), Ok(sum.to_lowercase()));
        assert_eq!(checksum(both.as_bytes(), "zip"), Err(UpdateError::NoBuild));
        for bad in [format!("{sum}  a\n{sum}  a\n"), "zz  a\n".into()] {
            assert!(matches!(
                checksum(bad.as_bytes(), "a"),
                Err(UpdateError::Malformed(_))
            ));
        }
    }

    #[test]
    fn versions_may_start_with_v() {
        assert_eq!(parse_version(" v0.2.0 "), Ok(Version::new(0, 2, 0)));
        assert!(parse_version("0.2").is_err());
        assert!(parse_version("../0.2.0").is_err());
    }
}
