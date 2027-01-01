//! Why another machine gave no answer.

use crate::DaemonError;

pub(crate) enum Unheard {
    Away,
    Other(DaemonError),
}

/// For callers with a name for a machine that is away.
impl Unheard {
    pub(crate) fn or_away(self, away: impl Into<DaemonError>) -> DaemonError {
        match self {
            Self::Away => away.into(),
            Self::Other(error) => error,
        }
    }
}
