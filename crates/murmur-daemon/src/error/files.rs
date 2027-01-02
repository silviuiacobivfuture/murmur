//! Files that do not arrive, and what no other part explains.

use super::DaemonError;

/// Code, message, reason and fix.
pub(super) fn parts(
    error: &DaemonError,
) -> (&'static str, &'static str, &'static str, &'static str) {
    match error {
        DaemonError::FileUnavailable => (
            "file.unavailable",
            "the file is not here yet",
            "no machine that has it is online",
            "switch on the machine that sent it, then try again",
        ),
        DaemonError::Cancelled => (
            "file.cancelled",
            "the file did not arrive, because you stopped it",
            "murmur does not fetch a file that you stopped",
            "fetch the rest in Transfers, or save the file",
        ),
        DaemonError::TransferOver => (
            "file.transfer_over",
            "this file is not on its way any more",
            "it arrived, or it ended before murmur started again",
            "to get the file, save it from the message or the clipboard",
        ),
        _ => (
            "daemon.internal",
            "murmur failed",
            "",
            "run `murmur doctor`",
        ),
    }
}

impl From<std::io::Error> for DaemonError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error.to_string())
    }
}
