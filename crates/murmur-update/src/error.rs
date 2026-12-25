use std::{
    fmt,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

use murmur_core::Diagnostic;
use semver::Version;

/// Why an update did not happen. Unless a variant says otherwise, the installed
/// program is unchanged.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// This build does not know the release address or the public key.
    NotConfigured(&'static str),
    InvalidVersion(String),
    /// There is no ready-made program for this system.
    NoBuild,
    /// An address that is not HTTPS.
    InsecureAddress(String),
    Download {
        file: String,
        reason: String,
    },
    /// The release, or a file in it, does not exist.
    NotFound {
        file: String,
        version: Option<Version>,
    },
    TooLarge {
        file: String,
        limit: u64,
    },
    Signature(String),
    /// Signed, but not a murmur release as this version understands it.
    Malformed(String),
    WrongVersion {
        wanted: Version,
        signed: Version,
    },
    Downgrade {
        current: Version,
        latest: Version,
    },
    Checksum(String),
    Archive(String),
    /// The new program did not start, or reported another version.
    NotRunnable {
        version: Option<Version>,
        reason: String,
    },
    Managed {
        program: PathBuf,
        manager: &'static str,
        fix: &'static str,
    },
    BuildFolder(PathBuf),
    ReadOnly(PathBuf),
    DiskFull(PathBuf),
    Io {
        path: PathBuf,
        reason: String,
    },
    Busy,
    NoPrevious(PathBuf),
    /// The new version failed its health check and the old one is running again.
    Unhealthy {
        version: Version,
        restored: Version,
        reason: String,
    },
    /// The old version was put back, but the service does not answer.
    ServiceDown {
        restored: Version,
        reason: String,
    },
    /// The new version failed and the old one could not be put back.
    Restore {
        program: PathBuf,
        previous: PathBuf,
        reason: String,
    },
}

impl UpdateError {
    /// Sorts a file error into what the Human can do about it.
    pub(crate) fn file(path: &Path, error: &io::Error) -> Self {
        let path = path.to_path_buf();
        match error.kind() {
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::ReadOnly(path),
            ErrorKind::StorageFull | ErrorKind::QuotaExceeded => Self::DiskFull(path),
            _ => Self::Io {
                path,
                reason: error.to_string(),
            },
        }
    }
}

/// Reasons can quote a server or another program, so they are kept to one line.
pub(crate) fn clean(text: &str) -> String {
    let line: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(300)
        .collect();
    line.trim().to_owned()
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConfigured(_) => write!(f, "this build of murmur cannot update itself"),
            Self::InvalidVersion(text) => write!(f, "{text:?} is not a version"),
            Self::NoBuild => write!(f, "murmur has no ready-made program for this system"),
            Self::InsecureAddress(address) => write!(f, "{address:?} is not a safe address"),
            Self::Download { file, .. } => write!(f, "{file} could not be downloaded"),
            Self::NotFound {
                version: Some(version),
                ..
            } => write!(f, "murmur {version} was not found"),
            Self::NotFound { .. } => write!(f, "no published release was found"),
            Self::TooLarge { file, .. } => write!(f, "{file} is too large to be genuine"),
            Self::Signature(_) => write!(f, "the release is not signed by murmur's key"),
            Self::Malformed(_) => write!(f, "the release is not in a form murmur understands"),
            Self::WrongVersion { wanted, signed } => write!(
                f,
                "murmur {wanted} was requested, but the download is {signed}"
            ),
            Self::Downgrade { current, latest } => write!(
                f,
                "the latest release, {latest}, is older than this version, {current}"
            ),
            Self::Checksum(file) => write!(f, "{file} is damaged"),
            Self::Archive(_) => write!(f, "the download could not be unpacked"),
            Self::NotRunnable {
                version: Some(version),
                ..
            } => write!(f, "murmur {version} does not run on this system"),
            Self::NotRunnable { .. } => write!(f, "the previous version of murmur does not run"),
            Self::Managed { manager, .. } => write!(f, "murmur was installed by {manager}"),
            Self::BuildFolder(_) => write!(f, "this murmur runs from a build folder"),
            Self::ReadOnly(path) => write!(f, "{} cannot be changed", path.display()),
            Self::DiskFull(_) => write!(f, "the disk is full"),
            Self::Io { path, .. } => write!(f, "{} could not be used", path.display()),
            Self::Busy => write!(f, "another update is running"),
            Self::NoPrevious(_) => write!(f, "there is no previous version to go back to"),
            Self::Unhealthy {
                version, restored, ..
            } => write!(
                f,
                "murmur {version} did not work, so {restored} is back in place"
            ),
            Self::ServiceDown { restored, .. } => write!(
                f,
                "murmur {restored} is back in place, but its service does not answer"
            ),
            Self::Restore { .. } => {
                write!(
                    f,
                    "the new version did not work, and the old one is not back"
                )
            }
        }
    }
}

impl std::error::Error for UpdateError {}

impl Diagnostic for UpdateError {
    fn code(&self) -> &'static str {
        match self {
            Self::NotConfigured(_) => "update.not_configured",
            Self::InvalidVersion(_) => "update.version",
            Self::NoBuild => "update.no_build",
            Self::InsecureAddress(_) => "update.address",
            Self::Download { .. } => "update.download",
            Self::NotFound { .. } => "update.not_found",
            Self::TooLarge { .. } => "update.too_large",
            Self::Signature(_) => "update.signature",
            Self::Malformed(_) => "update.malformed",
            Self::WrongVersion { .. } => "update.wrong_version",
            Self::Downgrade { .. } => "update.downgrade",
            Self::Checksum(_) => "update.checksum",
            Self::Archive(_) => "update.archive",
            Self::NotRunnable { .. } => "update.not_runnable",
            Self::Managed { .. } => "update.managed",
            Self::BuildFolder(_) => "update.build_folder",
            Self::ReadOnly(_) => "update.read_only",
            Self::DiskFull(_) => "update.disk_full",
            Self::Io { .. } => "update.io",
            Self::Busy => "update.busy",
            Self::NoPrevious(_) => "update.no_previous",
            Self::Unhealthy { .. } => "update.unhealthy",
            Self::ServiceDown { .. } => "update.service_down",
            Self::Restore { .. } => "update.restore",
        }
    }

    fn why(&self) -> String {
        match self {
            Self::NotConfigured(what) => format!("it was built without {what}"),
            Self::InvalidVersion(_) => "a version has three numbers".into(),
            Self::NoBuild => {
                "builds exist for Linux with glibc and macOS (x86_64 and arm64), and Windows (x86_64)"
                    .into()
            }
            Self::InsecureAddress(_) => "releases are only fetched over HTTPS".into(),
            Self::Download { reason, .. }
            | Self::Signature(reason)
            | Self::Malformed(reason)
            | Self::Archive(reason)
            | Self::NotRunnable { reason, .. }
            | Self::Io { reason, .. }
            | Self::Unhealthy { reason, .. }
            | Self::ServiceDown { reason, .. }
            | Self::Restore { reason, .. } => clean(reason),
            Self::NotFound { file, .. } => format!("the server has no {file} for it"),
            Self::TooLarge { limit, .. } => format!("murmur accepts at most {limit} bytes for it"),
            Self::WrongVersion { .. } => {
                "the signature is genuine, but it belongs to another release".into()
            }
            Self::Downgrade { .. } => {
                "an old release offered as the latest can bring back fixed security problems".into()
            }
            Self::Checksum(_) => "its checksum is not the signed one".into(),
            Self::Managed { program, .. } => format!(
                "{} belongs to it, and it would undo or trip over a change",
                program.display()
            ),
            Self::BuildFolder(program) => {
                format!("the next build would overwrite {}", program.display())
            }
            Self::ReadOnly(_) => {
                "it belongs to another user, or is on a read-only file system".into()
            }
            Self::DiskFull(path) => format!("{} could not be written", path.display()),
            Self::Busy => "two at once could mix up the versions".into(),
            Self::NoPrevious(path) => format!("{} does not exist", path.display()),
        }
    }

    fn fix(&self) -> String {
        match self {
            Self::NotConfigured(_) => "install a published release, or rebuild from source".into(),
            Self::InvalidVersion(_) => "write it like this: 0.2.0".into(),
            Self::NoBuild => "build murmur from source".into(),
            Self::InsecureAddress(_) => "use an address that starts with https://".into(),
            Self::Download { .. } => "check the internet connection, then try again".into(),
            Self::NotFound { .. } => "check the version on the releases page, or try later".into(),
            Self::TooLarge { .. } | Self::Checksum(_) | Self::Archive(_) => {
                "try again; if it repeats, report it and keep the version you have".into()
            }
            Self::Signature(_) | Self::WrongVersion { .. } => {
                "keep the version you have, try again later, and report it if it repeats".into()
            }
            Self::Malformed(_) => "install the release with its install script".into(),
            Self::Downgrade { latest, .. } => {
                format!("if you do want the older one: murmur update --version {latest}")
            }
            Self::NotRunnable { .. } => {
                "keep the version you have, and report this with your system's name and version"
                    .into()
            }
            Self::Managed { fix, .. } => (*fix).into(),
            Self::BuildFolder(_) => {
                "rebuild it, or install a release and run `murmur update` from there".into()
            }
            Self::ReadOnly(_) => {
                "run the install script, which installs to a folder of your own".into()
            }
            Self::DiskFull(_) => "free some space, then run the command again".into(),
            Self::Io { .. } => "check the folder and the disk, then try again".into(),
            Self::Busy => "wait for it to finish, then run `murmur --version`".into(),
            Self::NoPrevious(_) => {
                "choose a version instead, such as: murmur update --version 0.1.0".into()
            }
            Self::Unhealthy { .. } => {
                "nothing more is needed now; report it so that the next version works".into()
            }
            Self::ServiceDown { .. } => "murmur service restart".into(),
            Self::Restore {
                program, previous, ..
            } => format!(
                "rename {} to {}, then run: murmur service restart",
                previous.display(),
                program.display()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_disk_is_recognised() {
        if !Path::new("/dev/full").exists() {
            return;
        }
        let error = fs_write("/dev/full").unwrap_err();
        let error = UpdateError::file(Path::new("/x"), &error);
        assert_eq!(error.code(), "update.disk_full");
    }

    fn fs_write(path: &str) -> io::Result<()> {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .open(path)?
            .write_all(b"x")
    }

    #[test]
    fn reasons_cannot_control_the_terminal() {
        let error = UpdateError::Signature("a\x1b[2J\nb".into());
        assert_eq!(error.why(), "a [2J b");
    }
}
