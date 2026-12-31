//! What a phone installs, and how a Human recognizes it.

use aws_lc_rs::digest::{SHA256, digest};
use base64::{Engine, engine::general_purpose::STANDARD};

/// The SHA-256 fingerprint of an authority, in four lines, as phones and `openssl`
/// show it.
pub fn fingerprint(authority: &[u8]) -> String {
    let pairs: Vec<_> = hash(authority).iter().map(|b| format!("{b:02X}")).collect();
    let lines: Vec<_> = pairs.chunks(8).map(|line| line.join(" ")).collect();
    lines.join("\n")
}

/// The profile that an iPhone installs. A phone can have those of several
/// authorities, and installing one again replaces it.
pub fn profile(authority: &[u8], title: &str, about: &str) -> String {
    let hash = hash(authority);
    let mark: String = hash[..8].iter().map(|b| format!("{b:02x}")).collect();
    // The texts last, since only they could contain a placeholder.
    include_str!("murmur.mobileconfig")
        .replace("{{authority}}", &STANDARD.encode(authority))
        .replace("{{mark}}", &mark)
        .replace("{{inner}}", &uuid(&hash[..16]))
        .replace("{{outer}}", &uuid(&hash[16..]))
        .replace("{{title}}", &escaped(title))
        .replace("{{about}}", &escaped(about))
}

fn hash(authority: &[u8]) -> Vec<u8> {
    digest(&SHA256, authority).as_ref().to_vec()
}

fn uuid(bytes: &[u8]) -> String {
    let hex = |part: &[u8]| part.iter().map(|b| format!("{b:02X}")).collect::<String>();
    let parts = [
        &bytes[..4],
        &bytes[4..6],
        &bytes[6..8],
        &bytes[8..10],
        &bytes[10..],
    ];
    parts.map(hex).join("-")
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
