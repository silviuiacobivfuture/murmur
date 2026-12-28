use std::fmt;

use murmur_core::Diagnostic;

/// Why something did not work with Plane. Texts from the server are shortened,
/// cleaned, and never contain the key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaneError {
    /// What was typed is not the address of a server.
    Address {
        address: String,
        reason: &'static str,
    },
    /// Without encryption, to a server that is not in a private network.
    Insecure(String),
    /// What was typed cannot be a key.
    KeyForm,
    /// A certificate that was given as a file cannot be read.
    CertificateFile,
    /// Something else that was given to this crate cannot be right.
    Input(&'static str),
    Unreachable {
        address: String,
        reason: String,
    },
    /// The server's certificate is not trusted.
    Certificate {
        address: String,
        reason: String,
    },
    Timeout {
        address: String,
    },
    /// The server sends to another address, which is not followed with the key.
    Redirect {
        address: String,
        to: String,
    },
    NotPlane {
        address: String,
    },
    /// This Plane does not have what murmur needs.
    TooOld {
        found: String,
        needed: &'static str,
    },
    /// This Plane has only the version 2 of the API.
    OnlyV2,
    WrongKey,
    /// The key works, but not in this workspace, or there is no such workspace.
    NoWorkspace(String),
    Forbidden {
        reason: String,
    },
    /// Does not exist, was deleted, or cannot be seen with this key.
    NotFound(&'static str),
    /// Plane did not accept what was sent.
    Rejected {
        reason: String,
    },
    /// It contradicts something that is already there.
    Conflict(&'static str),
    /// Too many requests with this key, by anybody.
    RateLimit {
        /// After how many seconds it is worth trying again.
        seconds: u64,
    },
    /// The server has a problem of its own.
    Server {
        status: u16,
    },
    TooLarge {
        limit: usize,
    },
    /// An answer that is not what Plane sends.
    Broken {
        reason: String,
    },
    /// The answer to a change was lost, and it could not be found out whether
    /// Plane made it. It was not sent a second time.
    Unsure(&'static str),
    /// This Plane has no way to do it.
    Unsupported(&'static str),
}

impl PlaneError {
    /// Whether the same call may work a little later without anybody doing
    /// something. A change that ended with [`PlaneError::Unsure`] is not among them.
    pub fn is_temporary(&self) -> bool {
        matches!(
            self,
            Self::Unreachable { .. }
                | Self::Timeout { .. }
                | Self::RateLimit { .. }
                | Self::Server { .. }
        )
    }
}

impl fmt::Display for PlaneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Address { address, .. } => {
                write!(f, "{address:?} is not the address of a Plane server")
            }
            Self::Insecure(address) => write!(f, "{address} is not encrypted"),
            Self::KeyForm => write!(f, "this is not a key of Plane"),
            Self::CertificateFile => write!(f, "the certificate cannot be read"),
            Self::Input(_) => write!(f, "this cannot be sent to Plane"),
            Self::Unreachable { address, .. } => write!(f, "{address} cannot be reached"),
            Self::Certificate { address, .. } => {
                write!(f, "the certificate of {address} is not trusted")
            }
            Self::Timeout { address } => write!(f, "{address} did not answer in time"),
            Self::Redirect { address, .. } => write!(f, "{address} sends to another address"),
            Self::NotPlane { address } => write!(f, "there is no Plane at {address}"),
            Self::TooOld { found, .. } => write!(f, "this Plane is too old: {found}"),
            Self::OnlyV2 => write!(f, "murmur cannot talk to this Plane yet"),
            Self::WrongKey => write!(f, "Plane does not accept the key"),
            Self::NoWorkspace(slug) => write!(f, "the key does not open the workspace {slug:?}"),
            Self::Forbidden { .. } => write!(f, "the owner of the key may not do this in Plane"),
            Self::NotFound(what) => write!(f, "Plane does not have {what}"),
            Self::Rejected { .. } => write!(f, "Plane did not accept this"),
            Self::Conflict(_) => write!(f, "this contradicts what Plane already has"),
            Self::RateLimit { .. } => write!(f, "too many requests to Plane"),
            Self::Server { .. } => write!(f, "Plane has a problem"),
            Self::TooLarge { .. } => write!(f, "the answer of Plane is too large"),
            Self::Broken { .. } => write!(f, "the answer of Plane makes no sense"),
            Self::Unsure(what) => write!(f, "it is not known whether Plane {what}"),
            Self::Unsupported(what) => write!(f, "this Plane cannot {what}"),
        }
    }
}

impl std::error::Error for PlaneError {}

impl Diagnostic for PlaneError {
    fn code(&self) -> &'static str {
        match self {
            Self::Address { .. } => "plane.address",
            Self::Insecure(_) => "plane.insecure",
            Self::KeyForm => "plane.key_form",
            Self::CertificateFile => "plane.certificate_file",
            Self::Input(_) => "plane.input",
            Self::Unreachable { .. } => "plane.unreachable",
            Self::Certificate { .. } => "plane.certificate",
            Self::Timeout { .. } => "plane.timeout",
            Self::Redirect { .. } => "plane.redirect",
            Self::NotPlane { .. } => "plane.not_plane",
            Self::TooOld { .. } => "plane.too_old",
            Self::OnlyV2 => "plane.only_v2",
            Self::WrongKey => "plane.key",
            Self::NoWorkspace(_) => "plane.workspace",
            Self::Forbidden { .. } => "plane.forbidden",
            Self::NotFound(_) => "plane.not_found",
            Self::Rejected { .. } => "plane.rejected",
            Self::Conflict(_) => "plane.conflict",
            Self::RateLimit { .. } => "plane.rate_limit",
            Self::Server { .. } => "plane.server",
            Self::TooLarge { .. } => "plane.too_large",
            Self::Broken { .. } => "plane.broken",
            Self::Unsure(_) => "plane.unsure",
            Self::Unsupported(_) => "plane.unsupported",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::Address { reason, .. } | Self::Input(reason) => (*reason).into(),
            Self::Insecure(_) => {
                "the key would cross the internet readable for everybody on the way; http:// is \
                 only for this machine, private networks and tailnets"
                    .into()
            }
            Self::KeyForm => {
                "a key is one word of letters, digits and signs, without spaces".into()
            }
            Self::CertificateFile => {
                "it has to be a file in PEM form, with BEGIN CERTIFICATE".into()
            }
            Self::Unreachable { reason, .. }
            | Self::Certificate { reason, .. }
            | Self::Forbidden { reason }
            | Self::Rejected { reason }
            | Self::Broken { reason } => reason.clone(),
            Self::Timeout { .. } => "the server is slow, switched off, or behind a firewall".into(),
            Self::Redirect { to, .. } => {
                format!("it points to {to}; the key is never sent on to another address")
            }
            Self::NotPlane { .. } => {
                "a server answers there, but not as Plane does; Plane may be under another port \
                 or path"
                    .into()
            }
            Self::TooOld { needed, .. } => format!("murmur needs Plane {needed} or newer"),
            Self::OnlyV2 => "it has only version 2 of the API, and murmur uses version 1".into(),
            Self::WrongKey => {
                "it is wrong, expired or was deleted, or its owner is inactive".into()
            }
            Self::NoWorkspace(_) => {
                "there is no such workspace, or the owner of the key is not a member of it; Plane \
                 does not say which"
                    .into()
            }
            Self::NotFound(_) => {
                "it was deleted or archived, never existed, or this key cannot see it".into()
            }
            Self::Conflict(reason) => (*reason).into(),
            Self::RateLimit { seconds } => format!(
                "Plane allows 60 requests a minute for each key, for all programs together; the \
                 next is possible in {seconds} s"
            ),
            Self::Server { status } => format!("it answered with status {status}"),
            Self::TooLarge { limit } => {
                format!("murmur reads at most {} MB at once", limit / 1_000_000)
            }
            Self::Unsure(_) => {
                "the answer was lost; murmur did not send it again, so that nothing is made twice"
                    .into()
            }
            Self::Unsupported(_) => "its API has nothing for it".into(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::Address { .. } => {
                "enter the address you open Plane with, such as https://plane.example.com"
            }
            Self::Insecure(_) => "use https://, or the server's address in your tailnet",
            Self::KeyForm | Self::WrongKey => {
                "make a new key in Plane, under Profile settings, Personal access tokens"
            }
            Self::CertificateFile => "choose the certificate of the authority, not a key",
            Self::Input(_) => "correct it, then try again",
            Self::Unreachable { .. } | Self::Timeout { .. } => {
                "check that the server runs, and that this machine reaches it: open the address \
                 in a browser here"
            }
            Self::Certificate { .. } => {
                "if it is from your own authority, install that authority on this machine or give \
                 murmur its certificate"
            }
            Self::Redirect { .. } => "if that address is right, enter it instead",
            Self::NotPlane { .. } => "open the address in a browser; it has to show Plane",
            Self::TooOld { .. } => "update Plane on the server",
            Self::OnlyV2 => "update murmur",
            Self::NoWorkspace(_) => {
                "check the name after the server in Plane's address, and the members of the workspace"
            }
            Self::Forbidden { .. } => "give the owner of the key a higher role in Plane",
            Self::NotFound(_) => "check in Plane whether it is still there",
            Self::Rejected { .. } => "correct what Plane names, then try again",
            Self::Conflict(_) => "look at it in Plane, and change it there if needed",
            Self::RateLimit { .. } => "wait, or use a key that no other program uses",
            Self::Server { .. } => "try again later; if it stays, look at the logs of the server",
            Self::TooLarge { .. } => "shorten what is so long in Plane, such as a description",
            Self::Broken { .. } => "try again; if it stays, report it with the version of Plane",
            Self::Unsure(_) => "look in Plane before you repeat it",
            Self::Unsupported(_) => "do it in Plane itself",
        }
        .into()
    }
}
