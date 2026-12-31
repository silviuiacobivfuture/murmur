//! Requests that a phone signed with a key of its own.
//!
//! A browser can keep a key that no script can read, but only on an https page. Once
//! a phone gave the public half (`register`), its cookie opens nothing without a
//! signature, so a copy of the cookie is of no use. The scheme is in
//! `docs/ARCHITECTURE.md`, and `page/app/signing.js` is its other side.

use std::{
    collections::HashSet,
    fmt,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, SystemTime},
};

use aws_lc_rs::{
    digest::{SHA256, digest},
    signature::{ECDSA_P256_SHA256_FIXED, ParsedPublicKey, UnparsedPublicKey},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hyper::{HeaderMap, Method, Uri, http::request::Parts};
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::{
    WebError,
    api::parse,
    codes::{unhex, unix_millis},
    https::Scheme,
    phones::{Paired, Phones},
    respond::{Response, done, json},
};

const HEADER: &str = "x-murmur-signed";
/// For what a browser asks for by itself, which cannot have headers: the live
/// updates, pictures and downloads. It must be the last part of the query.
const QUERY: &str = "signed=";
const VERSION: &str = "murmur-phone-v1";
/// How far the time in a signature may be from the time here.
const APART: u64 = 60 * 1000;
/// A nonce is replaced after this long, and works for as long again.
const NONCE_LIFE: Duration = Duration::from_secs(10 * 60);
/// Used signatures that are remembered for one nonce. After this many comes a new one.
const MAX_USED: usize = 20_000;

/// The public half of a phone's key: a point on P-256, uncompressed.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct PhoneKey([u8; 65]);

impl TryFrom<String> for PhoneKey {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        let bytes = URL_SAFE_NO_PAD.decode(text).ok();
        let key = bytes.and_then(|bytes| <[u8; 65]>::try_from(bytes).ok());
        key.filter(|key| ParsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key).is_ok())
            .map(Self)
            .ok_or("this is not a key")
    }
}

impl From<PhoneKey> for String {
    fn from(key: PhoneKey) -> Self {
        URL_SAFE_NO_PAD.encode(key.0)
    }
}

impl fmt::Debug for PhoneKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PhoneKey({})", String::from(*self))
    }
}

/// What a phone says beside its request: `time.nonce.once.body.signature`.
struct Said<'a> {
    time: u64,
    nonce: [u8; 16],
    body: [u8; 32],
    signature: Vec<u8>,
    /// All of it but the signature.
    claims: [&'a str; 4],
}

impl<'a> Said<'a> {
    fn read(text: &'a str) -> Option<Self> {
        let mut parts = text.split('.');
        let mut next = || parts.next();
        let claims = [next()?, next()?, next()?, next()?];
        let signature = URL_SAFE_NO_PAD.decode(next()?).ok()?;
        let [time, nonce, once, body] = claims;
        // Only one way to write each of them.
        let is_time = time.len() == 13 && time.bytes().all(|byte| byte.is_ascii_digit());
        (is_time && parts.next().is_none() && unhex::<16>(once).is_some()).then_some(())?;
        Some(Self {
            time: time.parse().ok()?,
            nonce: unhex(nonce)?,
            body: unhex(body)?,
            signature,
            claims,
        })
    }

    /// The very text that the phone signs.
    fn message(&self, method: &Method, target: &str) -> String {
        let [time, nonce, once, body] = self.claims;
        format!("{VERSION}\n{method}\n{target}\n{time}\n{nonce}\n{once}\n{body}")
    }
}

struct Round {
    nonce: [u8; 16],
    since: Instant,
    /// Hashes of the texts that were signed, each with its key. Whoever sees a signature can
    /// make a second one for the same text, so signatures would not do.
    used: HashSet<[u8; 32]>,
}

/// The nonces of this server, newest first, and what was signed with them. They do
/// not outlive it, so nothing that was signed before a restart works after it.
#[derive(Default)]
pub(crate) struct Signatures(Mutex<Vec<Round>>);

impl Signatures {
    /// The phone whose cookie this is. If it has a key, it must have signed the
    /// request. `Paired::vouch` has to see the body as well.
    pub fn admit(
        &self,
        phones: &Phones,
        parts: &mut Parts,
        token: &str,
    ) -> Result<Option<Paired>, WebError> {
        let Some(mut paired) = phones.authenticate(token) else {
            return Ok(None);
        };
        if let Some(key) = paired.key {
            paired.body = Some(self.check(&key, parts)?);
        }
        Ok(Some(paired))
    }

    /// Returns the hash that the body must have, and takes the signature out of the
    /// address.
    fn check(&self, key: &PhoneKey, parts: &mut Parts) -> Result<[u8; 32], WebError> {
        let (target, asked) = split(&parts.uri);
        let said = match (header(&parts.headers), asked) {
            (Some(said), None) => said.to_owned(),
            (None, Some(said)) if parts.method == Method::GET => said.to_owned(),
            _ => return Err(WebError::Unsigned),
        };
        let target = target.to_owned();
        let said = Said::read(&said).ok_or(WebError::Unsigned)?;
        let message = said.message(&parts.method, &target);
        if said.time.abs_diff(unix_millis(SystemTime::now())) > APART {
            return Err(WebError::Unsigned);
        }
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, key.0)
            .verify(message.as_bytes(), &said.signature)
            .map_err(|_| WebError::Unsigned)?;
        let mark = digest(&SHA256, &[&key.0, message.as_bytes()].concat());
        let mark = mark.as_ref().try_into().map_err(|_| WebError::Unsigned)?;
        // Only what really comes from the phone takes up room.
        if !self.use_up(said.nonce, mark) {
            return Err(WebError::Unsigned);
        }
        parts.uri = target.parse().map_err(|_| WebError::Unsigned)?;
        Ok(said.body)
    }

    /// Whether the nonce still works and nothing with this mark was there before.
    fn use_up(&self, nonce: [u8; 16], mark: [u8; 32]) -> bool {
        let mut rounds = self.rounds();
        rounds.retain(|round| round.since.elapsed() < NONCE_LIFE * 2);
        let mut rounds = rounds.iter_mut();
        rounds
            .find(|round| round.nonce == nonce)
            .is_some_and(|round| round.used.len() < MAX_USED * 2 && round.used.insert(mark))
    }

    /// The nonce to sign with now, and the time here. Neither is a secret.
    pub fn fresh(&self) -> Result<Response, WebError> {
        #[derive(Serialize)]
        struct Fresh {
            nonce: String,
            time: u64,
            /// For how long the nonce surely works, in milliseconds.
            lasts: u64,
        }
        let mut rounds = self.rounds();
        let is_good =
            |round: &Round| round.since.elapsed() < NONCE_LIFE && round.used.len() < MAX_USED;
        if !rounds.first().is_some_and(is_good) {
            let mut nonce = [0; 16];
            getrandom::fill(&mut nonce).map_err(|error| WebError::Io(error.to_string()))?;
            let since = Instant::now();
            let used = HashSet::new();
            rounds.insert(0, Round { nonce, since, used });
            // The one before is still in use.
            rounds.truncate(2);
        }
        let nonce = rounds.first().map_or([0; 16], |round| round.nonce);
        json(&Fresh {
            nonce: nonce.iter().map(|byte| format!("{byte:02x}")).collect(),
            time: unix_millis(SystemTime::now()),
            lasts: NONCE_LIFE.as_millis() as u64,
        })
    }

    /// Gives a phone its key, once. The request must be signed with it, which
    /// shows that the phone has the other half.
    pub async fn register(
        &self,
        phones: &Arc<Phones>,
        mut parts: Parts,
        body: &[u8],
        mut paired: Paired,
    ) -> Result<Response, WebError> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Register {
            key: PhoneKey,
        }
        // Browsers can keep such a key only there.
        if !Scheme::is_secure(&parts) {
            return Err(WebError::NotOffered);
        }
        let Register { key } = parse(body)?;
        if let Some(known) = paired.key {
            // It may not have heard the first answer.
            return match known == key {
                true => Ok(done()),
                false => Err(WebError::KeyKnown),
            };
        }
        paired.body = Some(self.check(&key, &mut parts)?);
        paired.vouch(body)?;
        let phones = phones.clone();
        let saved = tokio::task::spawn_blocking(move || phones.set_key(&paired, key)).await;
        saved.map_err(|error| WebError::Io(error.to_string()))??;
        Ok(done())
    }

    fn rounds(&self) -> std::sync::MutexGuard<'_, Vec<Round>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub(crate) fn hash_of_body(body: &[u8]) -> [u8; 32] {
    let mut hash = [0; 32];
    hash.copy_from_slice(digest(&SHA256, body).as_ref());
    hash
}

/// `None` also if there are several, since only one of them can be meant.
fn header(headers: &HeaderMap) -> Option<&str> {
    let mut all = headers.get_all(HEADER).iter();
    let only = all.next().filter(|_| all.next().is_none());
    only.and_then(|value| value.to_str().ok())
}

/// The address as the phone signed it, and the signature if it is in there.
fn split(uri: &Uri) -> (&str, Option<&str>) {
    let whole = uri.path_and_query().map_or("/", |all| all.as_str());
    let at = whole.rfind(QUERY).filter(|at| *at > 0);
    match at.map(|at| (&whole[..at - 1], &whole[at - 1..at], &whole[at..])) {
        Some((before, "?" | "&", said)) => (before, said.strip_prefix(QUERY)),
        _ => (whole, None),
    }
}

#[cfg(test)]
#[path = "signature_tests.rs"]
mod tests;
