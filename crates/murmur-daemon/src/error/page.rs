//! What can go wrong with the page and with signing in there.

use std::fmt;

use murmur_core::{Diagnostic, Label};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PageError {
    /// The machine that should get the page is not there.
    Away(Label),
    /// Its page cannot start.
    Unable(Label),
    /// No machine would be left for the page.
    LastOne,
    /// Nobody can sign in before there is a password.
    NoPassword,
    /// Seconds until the next password is compared.
    Pause(u64),
    /// Of a program from before 0.9.
    NoRoles,
    NoCodes,
}

impl PageError {
    /// Code, message, reason and fix.
    fn parts(&self) -> (&'static str, String, String, &'static str) {
        match self {
            Self::Away(name) => (
                "page.away",
                format!("{name} cannot take the page now"),
                "it is off, asleep, or not on the network".into(),
                "switch it on, or choose another machine",
            ),
            Self::Unable(name) => (
                "page.unable",
                format!("the page cannot start on {name}"),
                "its address or port is not free there".into(),
                "run `murmur fix` on that machine, or choose another one",
            ),
            Self::LastOne => (
                "page.last_one",
                "no machine would be left that may serve the page".into(),
                "one of your machines has to".into(),
                "let another machine serve it first, or turn the page off with `murmur web disable`",
            ),
            Self::NoPassword => (
                "page.no_password",
                "nobody can sign in on the page yet".into(),
                "murmur has no password on this machine".into(),
                "run `murmur password` on the computer",
            ),
            Self::Pause(seconds) => (
                "page.pause",
                "too many wrong passwords".into(),
                format!("the next one is compared in {seconds} seconds"),
                "wait, then type the password of murmur again",
            ),
            Self::NoRoles => (
                "role.gone",
                "there is no main machine any more".into(),
                "each of your machines answers for the page, and one serves it".into(),
                "run `murmur web` to see which one, and `murmur web move` to change it",
            ),
            Self::NoCodes => (
                "web.no_codes",
                "a device needs no code any more".into(),
                "the page asks for the password of murmur".into(),
                "open the address of the page on the device, and type the password there",
            ),
        }
    }
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.parts().1)
    }
}

impl std::error::Error for PageError {}

impl Diagnostic for PageError {
    fn code(&self) -> &'static str {
        self.parts().0
    }

    fn why(&self) -> String {
        self.parts().2
    }

    fn fix(&self) -> String {
        self.parts().3.into()
    }
}
