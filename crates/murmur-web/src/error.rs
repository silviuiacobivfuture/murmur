use std::fmt;

use murmur_client::ClientError;
use murmur_core::{Diagnostic, Label};
use murmur_proto::{Failure, Refused};
use murmur_view::ViewError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    /// The address would expose the page beyond the tailnet.
    OpenAddress,
    AddressInUse,
    AddressMissing,
    Io(String),
    /// The daemon's phone storage failed.
    Store(String),
    UnknownPhone(Label),
    TooManyPhones,
    /// Nobody signed in on this device, or not any more.
    SignedOut,
    /// Of a phone that comes from another machine.
    BadPass,
    /// The phone has a key, and did not sign this with it.
    Unsigned,
    /// The phone has another key already.
    KeyKnown,
    Throttled {
        retry_after_secs: u64,
    },
    WrongHost,
    WrongOrigin,
    NotOffered,
    Invalid(String),
    /// Holds the limit in bytes.
    TooLarge(u64),
    TooSlow,
    Busy,
    /// There is no room for the file on this machine's disk.
    NoSpace,
    /// An uploaded file that is not here, or not this phone's.
    UnknownUpload,
    UnknownItem,
    /// The room has a PIN, which this phone has not given.
    Locked,
    /// The PIN of this other room protects the page.
    Elsewhere(Label),
    /// This other machine serves the page now, and this one only leads there. `None` while
    /// no machine serves it.
    Moved(Option<Label>),
    /// In the room of another Human, only the computer can set one.
    FirstPin,
    /// It manages rooms, and the page has no PIN. Holds the machine that serves it.
    OnlyHere(String),
    /// The viewer cannot show this file.
    View(ViewError),
    Daemon(ClientError),
}

impl WebError {
    /// The error in the form all interfaces show.
    pub fn failure(&self) -> Failure {
        match self {
            Self::Daemon(error) => error.failure(),
            Self::View(error) => Failure::from(error),
            Self::OnlyHere(machine) => Failure::from(&Refused::OnlyHere(machine.clone())),
            other => Failure::from(other),
        }
    }
}

impl From<ClientError> for WebError {
    fn from(error: ClientError) -> Self {
        Self::Daemon(error)
    }
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OpenAddress => "the web page cannot listen on every address",
            Self::AddressInUse => "the web page's port is already in use",
            Self::AddressMissing => "this machine does not have the web page's address",
            Self::Io(_) => "the web page could not do its work",
            Self::Store(_) => "the list of signed-in devices could not be read or saved",
            Self::UnknownPhone(name) => return write!(f, "no signed-in device is called {name}"),
            Self::TooManyPhones => "no more devices can sign in",
            Self::SignedOut => "this device is not signed in",
            Self::BadPass => "this device could not get in with its pass",
            Self::Unsigned => "this device did not sign the request",
            Self::KeyKnown => "this device has another key already",
            Self::Throttled { .. } => "too many failed attempts",
            Self::WrongHost => "the page was opened at an unknown address",
            Self::WrongOrigin => "the request came from another page",
            Self::NotOffered => "the web page does not offer this",
            Self::Invalid(_) => "the request could not be understood",
            Self::TooLarge(_) => "this is too large to send from the page",
            Self::TooSlow => "the request took too long",
            Self::Busy => "too much is open at once",
            Self::NoSpace => "there is no space for this file",
            Self::UnknownUpload => "the uploaded file is not here any more",
            Self::UnknownItem => "this entry is not here any more",
            Self::Locked => "this needs your PIN",
            Self::Elsewhere(name) => {
                return write!(f, "the PIN of the room {name} protects the web page");
            }
            Self::Moved(Some(name)) => return write!(f, "{name} serves the page now"),
            Self::Moved(None) => "no machine serves the page at the moment",
            Self::FirstPin => "the first PIN of this room is set on the computer",
            Self::OnlyHere(machine) => return Refused::OnlyHere(machine.clone()).fmt(f),
            Self::View(error) => return error.fmt(f),
            Self::Daemon(error) => return error.fmt(f),
        })
    }
}

impl std::error::Error for WebError {}

impl Diagnostic for WebError {
    fn code(&self) -> &'static str {
        match self {
            Self::OpenAddress => "web.open_address",
            Self::AddressInUse => "web.address_in_use",
            Self::AddressMissing => "web.address_missing",
            Self::Io(_) => "web.io",
            Self::Store(_) => "web.store",
            Self::UnknownPhone(_) => "web.unknown_phone",
            Self::TooManyPhones => "web.too_many_phones",
            Self::SignedOut => "web.signed_out",
            Self::BadPass => "web.bad_pass",
            Self::Unsigned => "web.unsigned",
            Self::KeyKnown => "web.key_known",
            Self::Throttled { .. } => "web.throttled",
            Self::WrongHost => "web.wrong_host",
            Self::WrongOrigin => "web.wrong_origin",
            Self::NotOffered => "web.not_offered",
            Self::Invalid(_) => "web.invalid",
            Self::TooLarge(_) => "web.too_large",
            Self::TooSlow => "web.too_slow",
            Self::Busy => "web.busy",
            Self::NoSpace => "web.no_room",
            Self::UnknownUpload => "web.unknown_upload",
            Self::UnknownItem => "web.unknown_item",
            // As the daemon calls them.
            Self::Locked => "control.locked",
            Self::Elsewhere(_) => "web.elsewhere",
            Self::Moved(_) => "page.elsewhere",
            Self::FirstPin => "web.first_pin",
            Self::OnlyHere(_) => "room.only_here",
            Self::View(error) => error.code(),
            Self::Daemon(error) => error.code(),
        }
    }

    fn why(&self) -> String {
        match self {
            Self::OpenAddress => "it may be reached only over the tailnet",
            Self::AddressInUse => "another program is listening there",
            Self::AddressMissing => "the tailnet is down, or its address changed",
            Self::Io(detail) | Self::Store(detail) | Self::Invalid(detail) => detail,
            Self::UnknownPhone(_) => "it never signed in, or was ended already",
            Self::TooManyPhones => "the limit is 64",
            Self::SignedOut => {
                "nobody signed in on it, it was ended, or it was not used for 30 days"
            }
            Self::BadPass => "a pass works once, for 30 days, and not after the device was ended",
            Self::Unsigned => "its cookie alone opens nothing, because the device has a key",
            Self::KeyKnown => "a device gets its key once",
            Self::Throttled { retry_after_secs } => {
                return format!("this device must wait {retry_after_secs} seconds");
            }
            Self::WrongHost => "only this machine's tailnet address and name are accepted",
            Self::WrongOrigin => "only murmur's own page may ask for changes",
            Self::NotOffered => {
                "setup, the murmur password and leaving can only be done on a computer"
            }
            Self::TooLarge(limit) => return format!("the limit is {}", size(*limit)),
            Self::TooSlow => "the connection is slow, or the daemon is busy",
            Self::Busy => "the page limits open connections, uploads and downloads",
            Self::NoSpace => "the computer's disk is almost full",
            Self::UnknownUpload => "uploads are deleted after an hour, and when the page restarts",
            Self::UnknownItem => "it was deleted to keep within the storage limits",
            Self::Locked => "the room asks for a PIN before you can act",
            Self::Elsewhere(_) => "all rooms of a machine share one page",
            Self::Moved(Some(_)) => "one of your machines serves it, and the others lead there",
            Self::Moved(None) => "another one of your machines takes it over within seconds",
            Self::FirstPin => {
                "with it, a lost phone could bring machines into this room in your name"
            }
            Self::OnlyHere(machine) => return Refused::OnlyHere(machine.clone()).why(),
            Self::View(error) => return error.why(),
            Self::Daemon(error) => return error.why(),
        }
        .into()
    }

    fn fix(&self) -> String {
        match self {
            Self::OpenAddress => "give it the machine's tailnet address",
            Self::AddressInUse => "stop the other program, or choose another port",
            Self::AddressMissing => "connect Tailscale, then run `murmur web enable`",
            Self::Io(_) => "try again; if it repeats, run `murmur doctor`",
            Self::Store(_) => "run `murmur doctor`, then try again",
            Self::UnknownPhone(_) => "run `murmur web devices` to see the devices",
            Self::TooManyPhones => "end one with `murmur web end`",
            Self::SignedOut | Self::BadPass => "type the password of murmur on the page",
            Self::Unsigned => "reload the page; if it repeats, sign in again",
            Self::KeyKnown => "end this device, then sign in again",
            Self::Throttled { .. } => "wait, then try again",
            Self::WrongHost => "open the address shown by `murmur status`",
            Self::WrongOrigin => "open the page itself and try there",
            Self::NotOffered => "use murmur on the computer",
            Self::Invalid(_) => "reload the page",
            Self::TooLarge(_) => "make it smaller, or send it from a computer",
            Self::TooSlow => "try again",
            Self::Busy => "wait for other files, or close other murmur tabs, then try again",
            Self::NoSpace => "free some space on the computer, then try again",
            Self::UnknownUpload => "send it again",
            Self::UnknownItem => "look for it on another machine",
            Self::Locked => "enter it and try again",
            Self::Elsewhere(_) => "enter the PIN in that room, then try again",
            Self::Moved(Some(_)) => "reload the page; it opens there",
            Self::Moved(None) => "wait a moment, then reload the page",
            Self::FirstPin => "run `murmur pin set` there, for this room",
            Self::OnlyHere(machine) => return Refused::OnlyHere(machine.clone()).fix(),
            Self::View(error) => return error.fix(),
            Self::Daemon(error) => return error.fix(),
        }
        .into()
    }
}

fn size(bytes: u64) -> String {
    match bytes >> 20 {
        0 => format!("{} KB", bytes >> 10),
        megabytes @ 1..1024 => format!("{megabytes} MB"),
        megabytes => format!("{} GB", megabytes >> 10),
    }
}
