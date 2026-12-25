use std::fmt;

use murmur_core::Diagnostic;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairError {
    PasswordTooShort {
        minimum: usize,
    },
    PinTooShort {
        minimum: usize,
    },
    WrongPin,
    /// Wrong password or tampering. The two are deliberately not distinguished.
    Rejected,
    Malformed,
    Throttled {
        retry_after_secs: u64,
    },
    Internal,
}

impl fmt::Display for PairError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::PasswordTooShort { .. } => "the session password is too short",
            Self::PinTooShort { .. } => "the PIN is too short",
            Self::WrongPin => "the PIN is not correct",
            Self::Rejected => "the session password was not accepted",
            Self::Malformed => "the other machine sent an invalid pairing message",
            Self::Throttled { .. } => "too many failed attempts",
            Self::Internal => "pairing failed unexpectedly",
        })
    }
}

impl std::error::Error for PairError {}

impl Diagnostic for PairError {
    fn code(&self) -> &'static str {
        match self {
            Self::PasswordTooShort { .. } => "pair.password_too_short",
            Self::PinTooShort { .. } => "pin.too_short",
            Self::WrongPin => "pin.wrong",
            Self::Rejected => "pair.rejected",
            Self::Malformed => "pair.malformed",
            Self::Throttled { .. } => "pair.throttled",
            Self::Internal => "pair.internal",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::PasswordTooShort { minimum } | Self::PinTooShort { minimum } => {
                format!("it must have at least {minimum} characters")
            }
            Self::WrongPin => "it does not match the PIN set for this session".into(),
            Self::Rejected => "the password does not match this session".into(),
            Self::Malformed => "the machines may be running incompatible versions".into(),
            Self::Throttled { retry_after_secs } => {
                format!("new attempts are blocked for {retry_after_secs} seconds")
            }
            Self::Internal => "a cryptographic operation could not be completed".into(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::PasswordTooShort { .. } => "use several unrelated words",
            Self::Rejected => {
                "try again; if it is forgotten, run `murmur session password` \
                 on a machine that is already in the session"
            }
            Self::PinTooShort { .. } => "choose a longer one",
            Self::WrongPin => "try again; if it is forgotten, run `murmur pin reset`",
            Self::Malformed => "run `murmur update` on both machines, then try again",
            Self::Throttled { .. } => "wait, then try again",
            Self::Internal => "run `murmur doctor`",
        }
        .into()
    }
}
