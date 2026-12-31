//! What the certificates open, and above all what they do not, as rustls checks it.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::{
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use murmur_cert::{
    Authority, DAYS, Issued, Key, Place, fingerprint, is_good, is_public_key, issue, profile,
};
use rustls::{
    RootCertStore,
    client::{WebPkiServerVerifier, danger::ServerCertVerifier},
    crypto::aws_lc_rs::default_provider,
    pki_types::{CertificateDer, ServerName, UnixTime},
};

const DAY: u64 = 24 * 60 * 60;

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs()
}

fn place(address: &str, name: Option<&str>) -> Place {
    Place::new(address.parse().unwrap(), name)
}

/// Whether a browser that knows the authority opens this host.
fn opens_at(authority: &[u8], certificate: &[u8], host: &str, at: u64) -> bool {
    let mut roots = RootCertStore::empty();
    roots.add(CertificateDer::from(authority)).unwrap();
    let provider = Arc::new(default_provider());
    let verifier = WebPkiServerVerifier::builder_with_provider(roots.into(), provider);
    let host = ServerName::try_from(host.to_owned()).unwrap();
    let at = UnixTime::since_unix_epoch(Duration::from_secs(at));
    let certificate = CertificateDer::from(certificate);
    let checked = verifier.build().unwrap();
    checked
        .verify_server_cert(&certificate, &[], &host, &[], at)
        .is_ok()
}

fn opens(authority: &[u8], certificate: &[u8], host: &str) -> bool {
    opens_at(authority, certificate, host, now())
}

fn two() -> (Issued, [Key; 2], [Place; 2]) {
    let keys = [Key::new().unwrap(), Key::new().unwrap()];
    let places = [
        place("100.64.0.1", Some("Desk.example.ts.net.")),
        place("100.64.0.2", None),
    ];
    let asked = [0, 1].map(|at| (keys[at].public(), places[at].clone()));
    (issue(&asked).unwrap(), keys, places)
}

#[test]
fn each_machine_opens_only_at_its_own_address_and_name() {
    let (issued, ..) = two();
    let [desk, laptop] = [&issued.certificates[0], &issued.certificates[1]];
    for (host, certificate, expected) in [
        ("100.64.0.1", desk, true),
        ("desk.example.ts.net", desk, true),
        ("100.64.0.2", laptop, true),
        ("100.64.0.2", desk, false),
        ("100.64.0.1", laptop, false),
        ("desk.example.ts.net", laptop, false),
        ("laptop.example.ts.net", desk, false),
    ] {
        let found = opens(&issued.authority, certificate, host);
        assert_eq!(found, expected, "{host}");
    }
}

/// As if somebody had kept the key: whatever the authority signs, it counts only
/// within its limit.
#[test]
fn an_authority_opens_no_other_website() {
    for (own, name) in [
        (place("100.64.0.1", None), "murmur.invalid.example"),
        (place("fd7a:115c:a1e0::1", None), "bank.example"),
        (place("100.64.0.1", Some("desk.ts.net")), "bank.example"),
    ] {
        let authority = Authority::new(std::slice::from_ref(&own)).unwrap();
        let root = authority.certificate();
        let key = Key::new().unwrap().public();
        let sign = |places: &[Place]| authority.sign(&key, places).unwrap();
        assert!(opens(
            &root,
            &sign(std::slice::from_ref(&own)),
            &own.address.to_string()
        ));
        for foreign in ["203.0.113.7", "100.64.0.2", "fd7a:115c:a1e0::2"] {
            let certificate = sign(&[place(foreign, None)]);
            assert!(!opens(&root, &certificate, foreign), "{foreign}");
        }
        let certificate = sign(&[own.clone(), Place::new(own.address, Some(name))]);
        assert!(!opens(&root, &certificate, name), "{name}");
        // One foreign name spoils the whole certificate.
        assert!(!opens(&root, &certificate, &own.address.to_string()));
    }
}

#[test]
fn they_last_as_long_as_phones_allow_and_no_longer() {
    let (issued, ..) = two();
    let [certificate, _] = [&issued.certificates[0], &issued.certificates[1]];
    let at = |time| opens_at(&issued.authority, certificate, "100.64.0.1", time);
    let days = (issued.until - now()) / DAY;
    assert!(days >= DAYS as u64 - 2 && days < 825, "{days}");
    assert!(at(now()) && at(issued.until - 60));
    // A phone whose clock is a little behind.
    assert!(at(now() - DAY / 2));
    assert!(!at(issued.until + 60) && !at(now() - 2 * DAY));
}

#[test]
fn a_machine_uses_only_what_fits_it() {
    let (issued, [desk, laptop], places) = two();
    let good = |authority: &[u8], key: &Key, place: &Place| {
        is_good(authority, &issued.certificates[0], key, place, now()).is_ok()
    };
    assert!(good(&issued.authority, &desk, &places[0]));
    assert!(!good(&issued.authority, &laptop, &places[0]), "its key");
    assert!(!good(&issued.authority, &desk, &places[1]), "its address");
    let (other, ..) = two();
    assert!(!good(&other.authority, &desk, &places[0]), "its authority");
    assert!(!good(b"nonsense", &desk, &places[0]));
}

/// A machine with a changed murmur could offer one that opens every website.
#[test]
fn an_authority_without_a_limit_is_refused() {
    let key = Key::new().unwrap();
    let place = place("100.64.0.1", None);
    let mut params = rcgen::CertificateParams::default();
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    let secret = rcgen::KeyPair::generate().unwrap();
    let authority = rcgen::CertifiedIssuer::self_signed(params, secret).unwrap();
    let mut params = rcgen::CertificateParams::default();
    params.subject_alt_names = vec![rcgen::SanType::IpAddress(place.address)];
    let own = rcgen::KeyPair::try_from(key.secret().unwrap().to_vec()).unwrap();
    let certificate = params.signed_by(&own, &authority).unwrap();
    assert!(opens(authority.der(), certificate.der(), "100.64.0.1"));
    let refused = is_good(authority.der(), certificate.der(), &key, &place, now());
    let why = refused.unwrap_err().to_string();
    assert!(why.contains("every address"), "{why}");
}

/// Or one whose limit lets too much through.
#[test]
fn an_authority_with_a_wide_limit_is_refused() {
    use rcgen::{CidrSubnet, GeneralSubtree::DnsName, GeneralSubtree::IpAddress};
    let key = Key::new().unwrap();
    let place = place("100.64.0.1", Some("desk.tail1.ts.net"));
    let ip = |prefix| IpAddress(CidrSubnet::from_addr_prefix(place.address, prefix));
    let name = |name: &str| DnsName(name.into());
    let check = |permitted: Vec<_>, excluded: Vec<_>, place: &Place| {
        let mut params = rcgen::CertificateParams::default();
        params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        params.name_constraints = Some(rcgen::NameConstraints {
            permitted_subtrees: permitted,
            excluded_subtrees: excluded,
        });
        let secret = rcgen::KeyPair::generate().unwrap();
        let authority = rcgen::CertifiedIssuer::self_signed(params, secret).unwrap();
        let mut params = rcgen::CertificateParams::default();
        params.subject_alt_names = vec![rcgen::SanType::IpAddress(place.address)];
        let own = rcgen::KeyPair::try_from(key.secret().unwrap().to_vec()).unwrap();
        let certificate = params.signed_by(&own, &authority).unwrap();
        assert!(opens(authority.der(), certificate.der(), "100.64.0.1"));
        is_good(authority.der(), certificate.der(), &key, place, now()).is_ok()
    };
    let own = || vec![ip(32), name("desk.tail1.ts.net"), name("old.tail2.ts.net")];
    assert!(check(own(), vec![], &place));
    assert!(check(vec![ip(32), name("murmur.invalid")], vec![], &place));
    let nameless = Place::new(place.address, None);
    assert!(check(
        vec![ip(32), name("murmur.invalid")],
        vec![],
        &nameless
    ));
    assert!(!check(own(), vec![], &nameless));
    for wide in [
        vec![ip(31), name("desk.tail1.ts.net")],
        vec![ip(0), name("desk.tail1.ts.net")],
        vec![ip(32)],
        vec![ip(32), name("")],
        vec![ip(32), name("net")],
        vec![ip(32), name("ts.net")],
        vec![ip(32), name("www.bank.example")],
        vec![ip(32), name("desk.tail1.ts.net"), name("bank.example")],
    ] {
        let shown = format!("{wide:?}");
        assert!(!check(wide, vec![], &place), "{shown}");
    }
    assert!(!check(own(), vec![name("a.tail1.ts.net")], &place));
}

#[test]
fn a_key_comes_back_from_what_was_kept_and_others_are_refused() {
    let key = Key::new().unwrap();
    let again = Key::read(&key.secret().unwrap()).unwrap();
    assert_eq!(key.public(), again.public());
    assert!(Key::read(b"x").is_err());
    assert!(is_public_key(&key.public()));
    let mut off_the_curve = key.public();
    off_the_curve[64] ^= 1;
    for bad in [&off_the_curve[..], &[4; 65], &[0; 65], &[], &[4; 64]] {
        assert!(!is_public_key(bad));
        let asked = [(bad.to_vec(), place("100.64.0.1", None))];
        assert!(issue(&asked).is_err());
    }
}

#[test]
fn a_phone_gets_a_profile_and_a_fingerprint_to_compare() {
    let (first, ..) = two();
    let (second, ..) = two();
    let lines = fingerprint(&first.authority);
    assert_eq!(lines.lines().count(), 4);
    assert_eq!(lines.split_whitespace().count(), 32);
    let text = profile(&first.authority, "murmur <desk>", "a & b");
    assert!(text.contains("murmur &lt;desk&gt;") && text.contains("a &amp; b"));
    assert!(!text.contains("{{"));
    // Two authorities do not replace each other on a phone.
    let names = |text: &str| -> Vec<String> {
        let mut lines = text.lines().map(str::trim);
        let mut found = Vec::new();
        while let Some(line) = lines.next() {
            if ["<key>PayloadIdentifier</key>", "<key>PayloadUUID</key>"].contains(&line) {
                found.push(lines.next().unwrap().to_owned());
            }
        }
        found
    };
    let (one, two) = (
        names(&text),
        names(&profile(&second.authority, "murmur", "")),
    );
    assert_eq!((one.len(), two.len()), (4, 4));
    assert!(one.iter().all(|name| !two.contains(name)));
}
