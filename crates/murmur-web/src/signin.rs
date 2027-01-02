//! Signing in on the page with the password of murmur, and what a device that is signed
//! in may do about the page itself: where it is, and who else is signed in.
//!
//! The password goes to the daemon, which compares it. It is never kept, and no answer
//! has it. Wrong ones cost a pause that all machines of the Human count together.

use std::{net::IpAddr, sync::Arc};

use murmur_core::Label;
use murmur_proto::{PageAsk, PhoneId, Reply, Request, Secret};
use serde::Deserialize;

use crate::{
    WebError,
    api::parse,
    daemon::{Daemon, unexpected},
    passes::{Book, blocking},
    phones::{Paired, Phones},
};

/// Longer than any password that somebody types.
const MAX_PASSWORD: usize = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignIn {
    password: Secret,
    /// What the Human calls the device.
    name: Label,
}

/// Returns the name of the device, which gets a number if another one has it, and its
/// new token.
pub(crate) async fn sign_in(
    daemon: &Daemon,
    book: Option<Arc<dyn Book>>,
    phones: Arc<Phones>,
    body: &[u8],
    from: IpAddr,
) -> Result<(Label, String), WebError> {
    let SignIn { password, name } = parse(body)?;
    if password.0.len() > MAX_PASSWORD {
        return Err(WebError::Invalid("the password is too long".into()));
    }
    let asked = Request::Page(PageAsk::SignIn {
        password,
        name: name.clone(),
        from,
    });
    let Reply::Done = daemon.ask(&asked).await? else {
        return Err(unexpected());
    };
    let enter = move || {
        let names = book.as_ref().map(|book| book.names()).unwrap_or_default();
        let (id, name, token) = phones.add(&name, &names)?;
        if let Some(book) = book {
            // Nobody gets in without the Human hearing of it.
            book.signed_in(id, &name, from).map_err(|error| {
                let _ = phones.shut_out(|phone| phone.id == Some(id));
                WebError::Store(error)
            })?;
        }
        Ok((name, token))
    };
    blocking(enter).await
}

/// What the page may ask for about itself. Signing in is not in it.
#[derive(Deserialize)]
#[serde(tag = "ask", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Wish {
    /// `None`: murmur picks the machine.
    Move {
        // Left out is a mistake, and not `None`.
        #[serde(deserialize_with = "Option::deserialize")]
        to: Option<Label>,
    },
    Never {
        machine: Label,
        never: bool,
    },
    Known {
        device: PhoneId,
    },
    /// All devices but the one that asks.
    EndAll {},
}

impl Wish {
    pub(crate) fn of(body: &[u8], by: &Paired) -> Result<Request, WebError> {
        Ok(Request::Page(match parse(body)? {
            Self::Move { to } => PageAsk::Move { to },
            Self::Never { machine, never } => PageAsk::Never { machine, never },
            Self::Known { device } => PageAsk::Known { device },
            Self::EndAll {} => PageAsk::EndAll { keep: by.id },
        }))
    }
}
