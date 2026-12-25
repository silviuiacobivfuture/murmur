use std::fmt;

use murmur_core::Diagnostic;
use murmur_proto::Failure;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    NotRunning,
    /// The daemon answered with an error.
    Refused(Failure),
    Disconnected,
    Malformed,
    /// The system allows about 100 bytes for the path of a socket.
    PathTooLong,
    /// Another user of this computer has taken the place of the daemon.
    NotYours(String),
    Io(String),
}

impl ClientError {
    /// The error in the form all interfaces show.
    pub fn failure(&self) -> Failure {
        match self {
            Self::Refused(failure) => failure.clone(),
            other => Failure::from(other),
        }
    }
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotRunning => "the murmur daemon is not running",
            Self::Refused(failure) => &failure.message,
            Self::Disconnected => "the murmur daemon closed the connection",
            Self::Malformed => "the murmur daemon sent something unreadable",
            Self::NotYours(_) => "another user has taken the place of the murmur daemon",
            Self::PathTooLong | Self::Io(_) => "the murmur daemon cannot be reached",
        })
    }
}

impl std::error::Error for ClientError {}

impl Diagnostic for ClientError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotRunning => "daemon.not_running",
            Self::Refused(_) => "daemon.refused",
            Self::Disconnected => "daemon.disconnected",
            Self::Malformed => "daemon.malformed",
            Self::PathTooLong => "daemon.path_too_long",
            Self::NotYours(_) => "daemon.not_yours",
            Self::Io(_) => "daemon.io",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotRunning => "nothing is listening on its local socket".into(),
            Self::Refused(failure) => failure.why.clone(),
            Self::Disconnected => "it stopped or restarted".into(),
            Self::Malformed => "the daemon may be an older or newer version".into(),
            Self::PathTooLong => "the path of its local socket is too long for this system".into(),
            Self::NotYours(detail) | Self::Io(detail) => detail.clone(),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NotRunning => "run `murmur service start`",
            Self::Refused(failure) => &failure.fix,
            Self::Disconnected => "try again; if it repeats, run `murmur doctor`",
            Self::Malformed => "run `murmur service restart`",
            Self::PathTooLong => "set MURMUR_SOCKET to a shorter path, for all murmur programs",
            Self::NotYours(_) => {
                "set MURMUR_SOCKET to a path in a folder of your own, for all murmur programs"
            }
            Self::Io(_) => "run `murmur doctor`",
        }
        .into()
    }
}
