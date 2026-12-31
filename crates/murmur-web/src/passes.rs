//! How a phone that is paired with one machine gets into the page of another.
//!
//! While its page is open, a phone gets a pass for each machine that may serve
//! it (`give`). When its machine is gone, the page asks the others whether they
//! serve now (`here`), and goes to one that does. There the code of the pass
//! buys a cookie, once (`enter`).
//!
//! - **The code** travels behind `#`, which browsers never send, and then in the
//!   body of a request that only the page itself can make.
//! - **An address can belong to somebody else by now.** So before the phone goes
//!   there, it names its pass by the first half of the hash, and the answer must be
//!   the seal of that pass for this address (`seal_of`). Only the Human's machines
//!   can make it, from the whole hash. They make one only for an address of their
//!   own, so asking them on somebody's behalf is of no use. No code is sent for this.
//! - **Which phone it is** comes from its cookie, never from the page.

use std::sync::Arc;

use hyper::{
    header::{ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue},
    http::request::Parts,
};
use murmur_core::Label;
use murmur_proto::{PhoneId, Reply, Request, Secret};
use serde::{Deserialize, Serialize};

use crate::{
    WebError,
    api::parse,
    codes::{hash, random_hex, unhex},
    daemon::{Daemon, unexpected},
    https::Scheme,
    phones::{Given, Paired, Phones},
    respond::{Response, json},
};

/// A phone has no more passes than this.
const MAX_HELD: usize = 32;

/// What all of the Human's machines know about their phones. The daemon has it
/// from the log. Calls may block.
pub trait Book: Send + Sync {
    /// Uses up a pass for this machine. `None` if it is not good any more.
    /// `pairs`: whether it is one that pairs a new phone.
    fn redeem(&self, hash: [u8; 32], pairs: bool) -> Result<Option<Ticket>, String>;
    /// The pass for this machine whose hash begins like this, also one that was
    /// used.
    fn find(&self, beginning: [u8; 16]) -> Option<Found>;
    /// The names of all phones.
    fn names(&self) -> Vec<Label>;
    /// Gives a phone the name of another one, since they are the same device.
    /// Removing one then removes both.
    fn join(&self, phone: PhoneId, name: &Label) -> Result<(), String>;
}

/// Whom a pass lets in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    pub phone: PhoneId,
    /// `None` if it was not paired yet.
    pub name: Option<Label>,
    pub given: Given,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Found {
    pub hash: [u8; 32],
    /// It still lets the phone in.
    pub is_good: bool,
}

/// A new code and its hash. One that pairs is shown as a picture, so it is as
/// short as others of that kind.
pub fn new_code(pairs: bool) -> Result<(Secret, [u8; 32]), WebError> {
    let code = match pairs {
        true => random_hex::<16>()?,
        false => random_hex::<32>()?,
    };
    let hash = *hash(&code).as_bytes();
    Ok((Secret(code), hash))
}

/// How a pass is named, see `murmur_proto::Pass::mark`.
pub fn mark_of(hash: [u8; 32]) -> String {
    blake3::Hash::from_bytes(hash).to_hex().as_str().to_owned()
}

/// Shows at one address that the machine there knows the whole hash of a pass.
/// `url` is that of the page, or its host. It is the same over http and https.
pub fn seal_of(hash: [u8; 32], url: &str) -> String {
    let mut schemes = [Scheme::Http, Scheme::Https].into_iter();
    let host = schemes.find_map(|scheme| url.strip_prefix(scheme.prefix()));
    let host = host.unwrap_or(url);
    let host = host.split('/').next().unwrap_or_default();
    // Browsers leave these ports out.
    let host = host
        .strip_suffix(":80")
        .or(host.strip_suffix(":443"))
        .unwrap_or(host)
        .to_ascii_lowercase();
    blake3::keyed_hash(&hash, host.as_bytes())
        .to_hex()
        .to_string()
}

/// The hash that a mark stands for.
pub fn hash_of(mark: &str) -> Option<[u8; 32]> {
    unhex(mark)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Give {
    held: Vec<String>,
}

/// Passes for the phone that asks. It keeps those it has, if they are good.
pub(crate) async fn give(
    daemon: &Daemon,
    body: &[u8],
    paired: &Paired,
    scheme: Scheme,
) -> Result<Response, WebError> {
    let Give { held } = parse(body)?;
    if held.len() > MAX_HELD {
        return Err(WebError::Invalid("too many passes".into()));
    }
    // The daemon gives it one in a moment.
    let Some(phone) = paired.id else {
        return json(&Vec::<()>::new());
    };
    match daemon.ask(&Request::PhonePasses { phone, held }).await? {
        Reply::Passes { mut passes } => {
            for pass in &mut passes {
                // A page over https cannot ask one over http.
                let secure = pass.secure_url.take();
                if let Some(url) = secure.filter(|_| scheme == Scheme::Https) {
                    pass.url = url;
                }
            }
            json(&passes)
        }
        _ => Err(unexpected()),
    }
}

/// Whether the page is served here, at the address `host`, for a phone that is
/// still on the page of another machine. Any page may ask, but only who has a pass gets an answer.
/// So a stranger's page learns nothing from it.
pub(crate) async fn here(
    book: Option<Arc<dyn Book>>,
    parts: &Parts,
    host: &str,
) -> Result<Response, WebError> {
    #[derive(Serialize)]
    struct Here {
        seal: String,
        good: bool,
    }
    let query = parts.uri.query().unwrap_or_default();
    let beginning = query.strip_prefix("pass=").and_then(unhex::<16>);
    let (book, beginning) = book.zip(beginning).ok_or(WebError::NotOffered)?;
    let find = move || book.find(beginning).ok_or(WebError::NotOffered);
    let Found { hash, is_good } = blocking(find).await?;
    let mut response = json(&Here {
        seal: seal_of(hash, host),
        good: is_good,
    })?;
    let headers = response.headers_mut();
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    Ok(response)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enter {
    pass: Secret,
}

/// Lets a phone in with its pass. Returns its name and its new token, or none if
/// it keeps the one that it `had`.
pub(crate) async fn enter(
    book: Option<Arc<dyn Book>>,
    phones: Arc<Phones>,
    body: &[u8],
    had: Option<Paired>,
) -> Result<(Label, Option<String>), WebError> {
    let Enter { pass } = parse(body)?;
    let book = book.ok_or(WebError::BadPass)?;
    let enter = move || {
        let ticket = redeem(&*book, &pass.0, false)?;
        let name = ticket.name.ok_or(WebError::BadPass)?;
        // It was paired here on its own before phones were known everywhere. It
        // showed both, so it is the same device.
        if let Some(id) = had.and_then(|had| had.id) {
            if id != ticket.phone {
                book.join(id, &name).map_err(WebError::Store)?;
                phones.rename(id, &name)?;
            }
            return Ok((name, None));
        }
        let token = phones.let_in(ticket.phone, name.clone(), ticket.given)?;
        Ok((name, Some(token)))
    };
    blocking(enter).await
}

/// Pairs a new phone with a code that another machine made, and returns its name
/// and token.
pub(crate) async fn pair(
    book: Option<Arc<dyn Book>>,
    phones: Arc<Phones>,
    code: Option<String>,
    wanted: Label,
) -> Result<(Label, String), WebError> {
    let pair = move || {
        let names = book.as_ref().map(|book| book.names()).unwrap_or_default();
        let pass = match (code, &book) {
            (None, _) => None,
            (Some(code), Some(book)) => {
                let ticket = redeem(&**book, &code, true).map_err(|error| match error {
                    WebError::BadPass => WebError::BadCode,
                    error => error,
                })?;
                Some((ticket.phone, ticket.given))
            }
            (Some(_), None) => return Err(WebError::BadCode),
        };
        phones.add(&wanted, pass, &names)
    };
    blocking(pair).await
}

fn redeem(book: &dyn Book, code: &str, pairs: bool) -> Result<Ticket, WebError> {
    let found = book.redeem(*hash(code).as_bytes(), pairs);
    found.map_err(WebError::Store)?.ok_or(WebError::BadPass)
}

async fn blocking<T: Send + 'static>(
    action: impl FnOnce() -> Result<T, WebError> + Send + 'static,
) -> Result<T, WebError> {
    let done = tokio::task::spawn_blocking(action).await;
    done.map_err(|error| WebError::Io(error.to_string()))?
}
