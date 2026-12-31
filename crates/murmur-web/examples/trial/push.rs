//! Encrypts and signs a notification: RFC 8291 and RFC 8292.

use aws_lc_rs::{
    aead::{AES_128_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey},
    agreement::{ECDH_P256, PrivateKey, UnparsedPublicKey, agree},
    hkdf::{HKDF_SHA256, KeyType, Prk, Salt},
    rand::{SystemRandom, fill},
    signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hyper::Uri;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::Fallible;

const RECORD: u32 = 4096;
const PUBLIC: usize = 65;
/// What fits into one record with its header, the mark at its end and the tag.
const MOST: usize = 3000;
/// Apple refuses more than a day.
const SIGNED_FOR: u64 = 12 * 60 * 60;
/// Whom a push service can write to about this. Nobody in particular.
const CONTACT: &str = "https://github.com/silviuiacobivfuture/murmur";

/// As the browser gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Subscription {
    pub endpoint: String,
    pub keys: Keys,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keys {
    pub p256dh: String,
    pub auth: String,
}

struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

pub fn new_key() -> Fallible<Vec<u8>> {
    let random = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)?;
    Ok(key.as_ref().to_vec())
}

/// What the browser needs to subscribe.
pub fn public_key(key: &[u8]) -> Fallible<String> {
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key)?;
    Ok(URL_SAFE_NO_PAD.encode(pair.public_key()))
}

/// Only the push services of browsers. Anybody on the network can hand in a
/// subscription, and this machine must not call whatever that names.
pub fn is_push_service(endpoint: &str) -> bool {
    let Ok(uri) = endpoint.parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    let host = authority.host().to_ascii_lowercase();
    let is_known = matches!(
        host.as_str(),
        "fcm.googleapis.com" | "updates.push.services.mozilla.com"
    ) || [".push.apple.com", ".notify.windows.com"]
        .iter()
        .any(|end| host.ends_with(end));
    uri.scheme_str() == Some("https")
        && is_known
        && !authority.as_str().contains('@')
        && matches!(uri.port_u16(), None | Some(443))
}

/// The value of the header `Authorization`.
pub fn authorization(key: &[u8], endpoint: &str, now: u64) -> Fallible<String> {
    let uri: Uri = endpoint.parse()?;
    let authority = uri.authority().ok_or("the endpoint has no host")?;
    let claims = json!({
        "aud": format!("https://{authority}"),
        "exp": now + SIGNED_FOR,
        "sub": CONTACT,
    });
    let head = json!({"typ": "JWT", "alg": "ES256"});
    let part = |value: serde_json::Value| URL_SAFE_NO_PAD.encode(value.to_string());
    let signed = format!("{}.{}", part(head), part(claims));
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key)?;
    let signature = pair.sign(&SystemRandom::new(), signed.as_bytes())?;
    let signature = URL_SAFE_NO_PAD.encode(signature);
    let public = URL_SAFE_NO_PAD.encode(pair.public_key());
    Ok(format!("vapid t={signed}.{signature}, k={public}"))
}

pub fn encrypt(keys: &Keys, text: &[u8]) -> Fallible<Vec<u8>> {
    let mut salt = [0; 16];
    fill(&mut salt)?;
    encrypt_with(keys, text, &PrivateKey::generate(&ECDH_P256)?, salt)
}

/// With a key and a salt that must be used only once.
pub fn encrypt_with(
    keys: &Keys,
    text: &[u8],
    own: &PrivateKey,
    salt: [u8; 16],
) -> Fallible<Vec<u8>> {
    if text.len() > MOST {
        return Err("this is too long for a notification".into());
    }
    let theirs = decode(&keys.p256dh)?;
    let auth = decode(&keys.auth)?;
    if theirs.len() != PUBLIC || auth.len() != 16 {
        return Err("the keys of the subscription have the wrong length".into());
    }
    let public = own.compute_public_key()?;
    let (key, nonce) = secrets(own, &theirs, [&theirs, public.as_ref()], &auth, &salt)?;
    let mut sealed = text.to_vec();
    // The mark of the last record.
    sealed.push(2);
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut sealed)?;

    let mut all = salt.to_vec();
    all.extend(RECORD.to_be_bytes());
    all.push(u8::try_from(PUBLIC)?);
    all.extend(public.as_ref());
    all.append(&mut sealed);
    Ok(all)
}

/// What both sides work out. `publics` are those of the phone and of the sender.
pub fn secrets(
    own: &PrivateKey,
    theirs: &[u8],
    publics: [&[u8]; 2],
    auth: &[u8],
    salt: &[u8],
) -> Fallible<(LessSafeKey, Nonce)> {
    let peer = UnparsedPublicKey::new(&ECDH_P256, theirs);
    let failed: Box<dyn std::error::Error + Send + Sync> = "the key is not valid".into();
    let joined = agree(own, peer, failed, |shared| {
        Ok(Salt::new(HKDF_SHA256, auth).extract(shared))
    })?;
    let mut input = [0; 32];
    expand(
        &joined,
        &[b"WebPush: info\0", publics[0], publics[1]],
        &mut input,
    )?;
    let last = Salt::new(HKDF_SHA256, salt).extract(&input);
    let (mut key, mut nonce) = ([0; 16], [0; NONCE_LEN]);
    expand(&last, &[b"Content-Encoding: aes128gcm\0"], &mut key)?;
    expand(&last, &[b"Content-Encoding: nonce\0"], &mut nonce)?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key)?);
    Ok((key, Nonce::assume_unique_for_key(nonce)))
}

fn expand(from: &Prk, info: &[&[u8]], into: &mut [u8]) -> Fallible<()> {
    let length = Length(into.len());
    Ok(from.expand(info, length)?.fill(into)?)
}

/// Some browsers pad it.
fn decode(text: &str) -> Fallible<Vec<u8>> {
    Ok(URL_SAFE_NO_PAD.decode(text.trim_end_matches('='))?)
}
