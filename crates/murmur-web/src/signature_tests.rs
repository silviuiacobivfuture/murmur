#![allow(clippy::unwrap_used)]
use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use hyper::Request;

use crate::phones::{Phone, PhoneStore};

struct Nothing;

impl PhoneStore for Nothing {
    fn load(&self) -> Result<Vec<Phone>, String> {
        Ok(Vec::new())
    }
    fn save(&self, _: &[Phone]) -> Result<(), String> {
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// A phone with a key, and what the server needs to know it.
struct World {
    phones: Arc<Phones>,
    signatures: Signatures,
    token: String,
    pair: EcdsaKeyPair,
    nonce: String,
}

fn world() -> World {
    let phones = Phones::open(Box::new(Nothing)).unwrap();
    let (_, token) = phones.add(&"phone".parse().unwrap(), None, &[]).unwrap();
    let pair = EcdsaKeyPair::generate(&ECDSA_P256_SHA256_FIXED_SIGNING).unwrap();
    let key = URL_SAFE_NO_PAD.encode(pair.public_key().as_ref());
    let paired = phones.authenticate(&token).unwrap();
    phones.set_key(&paired, key.try_into().unwrap()).unwrap();
    let signatures = Signatures::default();
    let nonce = nonce(&signatures);
    World {
        phones,
        signatures,
        token,
        pair,
        nonce,
    }
}

fn nonce(signatures: &Signatures) -> String {
    signatures.fresh().unwrap();
    hex(&signatures.rounds()[0].nonce)
}

impl World {
    fn now() -> u64 {
        unix_millis(SystemTime::now())
    }

    fn sign(&self, method: &str, target: &str, (time, nonce): (u64, &str), body: &str) -> String {
        let once = random_hex();
        let body = hex(&hash_of_body(body.as_bytes()));
        let text = format!("{VERSION}\n{method}\n{target}\n{time}\n{nonce}\n{once}\n{body}");
        let signature = self.pair.sign(&SystemRandom::new(), text.as_bytes());
        let signature = URL_SAFE_NO_PAD.encode(signature.unwrap());
        format!("{time}.{nonce}.{once}.{body}.{signature}")
    }

    fn signed(&self, method: &str, target: &str, body: &str) -> String {
        self.sign(method, target, (Self::now(), &self.nonce), body)
    }

    /// The hash that the body must have, and the address without the signature.
    fn admit(&self, method: &str, target: &str, headers: &[&str]) -> Option<(Paired, String)> {
        let mut request = Request::builder().method(method).uri(target);
        for header in headers {
            request = request.header(HEADER, *header);
        }
        let (mut parts, ()) = request.body(()).unwrap().into_parts();
        let admitted = self.signatures.admit(&self.phones, &mut parts, &self.token);
        match admitted {
            Ok(paired) => Some((paired.unwrap(), parts.uri.to_string())),
            Err(error) => {
                assert_eq!(error, WebError::Unsigned);
                None
            }
        }
    }
}

fn random_hex() -> String {
    crate::codes::random_hex::<16>().unwrap()
}

#[tokio::test]
async fn a_request_is_good_once_and_only_as_it_was_signed() {
    let world = world();
    let said = world.signed("POST", "/api/send", "{}");
    let (paired, _) = world.admit("POST", "/api/send", &[&said]).unwrap();
    assert_eq!(paired.vouch(b"{}"), Ok(()));
    assert_eq!(paired.vouch(b"{ }"), Err(WebError::Unsigned));
    assert!(
        world.admit("POST", "/api/send", &[&said]).is_none(),
        "again"
    );

    assert!(world.admit("POST", "/api/send", &[]).is_none());
    for (method, target) in [
        ("GET", "/api/send"),
        ("POST", "/api/share"),
        ("POST", "/api/send?"),
    ] {
        let said = world.signed("POST", "/api/send", "{}");
        assert!(world.admit(method, target, &[&said]).is_none(), "{target}");
    }
    let said = world.signed("POST", "/api/send", "{}");
    assert!(world.admit("POST", "/api/send", &[&said, &said]).is_none());
    assert!(world.admit("POST", "/api/send", &[&said]).is_some());
}

/// An ECDSA signature can be turned into a second one for the same text by anyone.
#[tokio::test]
async fn another_signature_of_the_same_text_is_a_replay() {
    const ORDER: &str = "ffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551";
    let world = world();
    let said = world.signed("GET", "/api/status", "");
    assert!(world.admit("GET", "/api/status", &[&said]).is_some());
    let (claims, signature) = said.rsplit_once('.').unwrap();
    let mut twin = URL_SAFE_NO_PAD.decode(signature).unwrap();
    let mut borrowed = 0;
    for (at, order) in unhex::<32>(ORDER).unwrap().into_iter().enumerate().rev() {
        let left = i16::from(order) - i16::from(twin[32 + at]) - borrowed;
        borrowed = i16::from(left < 0);
        twin[32 + at] = left.rem_euclid(256) as u8;
    }
    let text = Said::read(&said)
        .unwrap()
        .message(&Method::GET, "/api/status");
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, world.pair.public_key())
        .verify(text.as_bytes(), &twin)
        .unwrap();
    let twin = format!("{claims}.{}", URL_SAFE_NO_PAD.encode(twin));
    assert!(world.admit("GET", "/api/status", &[&twin]).is_none());
}

#[tokio::test]
async fn an_address_can_carry_the_signature_only_for_reading() {
    let world = world();
    for (target, joined) in [("/api/events", '?'), ("/api/history?before=5", '&')] {
        let said = world.signed("GET", target, "");
        let whole = format!("{target}{joined}signed={said}");
        let (paired, routed) = world.admit("GET", &whole, &[]).unwrap();
        assert_eq!(routed, target);
        assert_eq!(paired.vouch(&[]), Ok(()));
        assert!(world.admit("GET", &whole, &[]).is_none(), "again");
        // Nothing may follow it, and only one of the two places counts.
        let said = world.signed("GET", target, "");
        let whole = format!("{target}{joined}signed={said}");
        assert!(world.admit("GET", &format!("{whole}&x=1"), &[]).is_none());
        assert!(world.admit("GET", &whole, &[&said]).is_none());
    }
    let said = world.signed("POST", "/api/send", "");
    let whole = format!("/api/send?signed={said}");
    assert!(world.admit("POST", &whole, &[]).is_none());
}

#[tokio::test]
async fn late_early_foreign_and_broken_ones_are_refused() {
    let world = world();
    let (now, nonce) = (World::now(), world.nonce.as_str());
    let at = |time| world.sign("GET", "/api/status", (time, nonce), "");
    let good = |said: &str| world.admit("GET", "/api/status", &[said]).is_some();
    assert!(good(&at(now - APART / 2)) && good(&at(now + APART / 2)));
    assert!(!good(&at(now - APART - 1000)) && !good(&at(now + APART + 5000)));
    let unknown = random_hex();
    assert!(!good(&world.sign(
        "GET",
        "/api/status",
        (now, &unknown),
        ""
    )));
    // The key of another phone.
    let other = self::world();
    assert!(!good(&other.sign("GET", "/api/status", (now, nonce), "")));

    let said = at(now);
    let parts: Vec<_> = said.split('.').collect();
    let changed = |place: usize, new: &str| {
        let mut parts = parts.clone();
        parts[place] = new;
        parts.join(".")
    };
    let time = (now + 1).to_string();
    let padded = format!("0{now}");
    for bad in [
        String::new(),
        ".....".into(),
        format!("{said}."),
        changed(0, &time),
        changed(0, &padded),
        changed(2, &random_hex()),
        changed(3, &hex(&hash_of_body(b"x"))),
        changed(4, ""),
        changed(4, &URL_SAFE_NO_PAD.encode([0; 64])),
    ] {
        assert!(!good(&bad), "{bad}");
    }
    assert!(good(&said));
}

#[tokio::test(start_paused = true)]
async fn a_nonce_ends_and_is_replaced_before_that() {
    let world = world();
    let said = |nonce: &str| world.sign("GET", "/", (World::now(), nonce), "");
    let good = |nonce: &str| world.admit("GET", "/", &[&said(nonce)]).is_some();
    let old = world.nonce.clone();
    assert_eq!(nonce(&world.signatures), old);
    tokio::time::advance(NONCE_LIFE).await;
    let new = nonce(&world.signatures);
    assert!(new != old && good(&old) && good(&new));
    tokio::time::advance(NONCE_LIFE).await;
    assert!(!good(&old) && good(&new));
    // Another server, or this one after a restart.
    let next = Signatures::default();
    let paired = Request::get("/").header(HEADER, said(&new));
    let (mut parts, ()) = paired.body(()).unwrap().into_parts();
    let refused = next.admit(&world.phones, &mut parts, &world.token);
    assert_eq!(refused.err(), Some(WebError::Unsigned));
}

/// Made with `page/app/signing.js`. `tests/signing.mjs` checks it as well.
#[test]
fn both_sides_agree_about_every_byte() {
    #[derive(Deserialize)]
    struct Example {
        key: PhoneKey,
        method: String,
        target: String,
        body: String,
        signed: String,
    }
    let example: Example = serde_json::from_str(include_str!("../tests/signed.json")).unwrap();
    let said = Said::read(&example.signed).unwrap();
    let method = example.method.parse().unwrap();
    let text = said.message(&method, &example.target);
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, example.key.0)
        .verify(text.as_bytes(), &said.signature)
        .unwrap();
    assert_eq!(said.body, hash_of_body(example.body.as_bytes()));
}
