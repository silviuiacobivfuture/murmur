//! Installs, checks and rolls back murmur releases.
//!
//! The version of a release comes from its signature, never from an address or
//! file name, so an old release cannot be passed off as the latest. Nothing is
//! unpacked or run before the signature and the checksum have been checked.
//!
//! The calls block. While one runs, the program should not stop at Ctrl+C: an
//! interrupted update is safe, but only the next update or rollback finishes it.

mod archive;
mod error;
mod fetch;
mod location;
mod probe;
mod release;
mod swap;

use std::path::{Path, PathBuf};

use aws_lc_rs::digest;
pub use error::UpdateError;
pub use location::installed_files;
pub use semver::Version;
use swap::Place;

/// Where releases come from and who signs them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Source {
    /// Such as `https://github.com/someone/murmur/releases`, or empty if this
    /// build has none.
    pub base_url: String,
    /// The minisign public key, or empty if this build has none.
    pub public_key: String,
}

impl Source {
    /// Meant for `option_env!`, so that a build without them still compiles and
    /// reports `update.not_configured`.
    pub fn github(owner: Option<&str>, public_key: Option<&str>) -> Self {
        let owner = owner.unwrap_or_default().trim();
        Self {
            base_url: if owner.is_empty() {
                String::new()
            } else {
                format!("https://github.com/{owner}/murmur/releases")
            },
            public_key: public_key.unwrap_or_default().trim().to_owned(),
        }
    }
}

/// The most bytes accepted for each file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The checksums and the signature, each.
    pub text: u64,
    pub archive: u64,
    pub program: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            text: 128 * 1024,
            archive: 256 * 1024 * 1024,
            program: 512 * 1024 * 1024,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Progress {
    Downloading { done: u64, total: Option<u64> },
    Installing,
    Confirming,
    Restoring,
}

/// The running service, as the updater sees it. Closures work too.
pub trait Service {
    /// Restarts the service with `program` and waits until it answers as
    /// `version`. On an error the previous program is put back, and this is
    /// called again for that one. Succeed if the Human has no service running.
    fn confirm(&mut self, program: &Path, version: &Version) -> Result<(), String>;

    fn progress(&mut self, _progress: Progress) {}
}

impl<F: FnMut(&Path, &Version) -> Result<(), String>> Service for F {
    fn confirm(&mut self, program: &Path, version: &Version) -> Result<(), String> {
        self(program, version)
    }
}

/// The result of [`Updater::check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Latest {
    pub version: Version,
    /// Whether it is newer than the running version.
    pub newer: bool,
    /// What is new, if the release says it. Signed like everything else.
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    UpToDate(Version),
    /// `from` is kept beside the program, for [`Updater::roll_back`].
    Changed {
        from: Version,
        to: Version,
    },
}

#[derive(Debug, Clone)]
pub struct Updater {
    source: Source,
    current: Version,
    program: PathBuf,
    limits: Limits,
}

impl Updater {
    /// `current` is the running version and `program` the path of the running
    /// program. Take both at startup: after an update the path may be stale.
    pub fn new(
        source: Source,
        current: &str,
        program: impl Into<PathBuf>,
    ) -> Result<Self, UpdateError> {
        Ok(Self {
            source,
            current: release::parse_version(current)?,
            program: program.into(),
            limits: Limits::default(),
        })
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// The latest release, from its verified signature. Changes nothing.
    pub fn check(&self) -> Result<Latest, UpdateError> {
        let release = self.release(None)?;
        let version = &release.version;
        Ok(Latest {
            newer: version.cmp_precedence(&self.current).is_gt(),
            // Nobody should miss a version because of them.
            notes: self.notes(&release).unwrap_or_default(),
            version: release.version,
        })
    }

    /// `None` for a release without any, or if they are not what was signed.
    fn notes(&self, release: &Verified) -> Option<String> {
        let expected = release::checksum(&release.sums, release::NOTES).ok()?;
        let address = self.address(Some(&release.version), release::NOTES);
        let notes = fetch::text(&address, release::NOTES, self.limits.text).ok()??;
        let actual = digest::digest(&digest::SHA256, &notes);
        let is_signed = release::hex(actual.as_ref()) == expected;
        String::from_utf8(notes).ok().filter(|_| is_signed)
    }

    /// Installs the latest release, or `wanted`, which may be an older one.
    pub fn install(
        &self,
        wanted: Option<&str>,
        service: &mut dyn Service,
    ) -> Result<Outcome, UpdateError> {
        let wanted = wanted.map(release::parse_version).transpose()?;
        self.configured()?;
        let target = target().ok_or(UpdateError::NoBuild)?;
        let place = Place::open(location::resolve(&self.program)?)?;
        place.settle(service)?;

        let installed = self.installed(&place);
        let release = self.release(wanted.as_ref())?;
        let version = release.version;
        match version.cmp_precedence(&installed) {
            std::cmp::Ordering::Equal if place.program().exists() => {
                return Ok(Outcome::UpToDate(version));
            }
            std::cmp::Ordering::Less if wanted.is_none() => {
                return Err(UpdateError::Downgrade {
                    current: installed,
                    latest: version,
                });
            }
            _ => {}
        }

        let ending = if cfg!(windows) { ".zip" } else { ".tar.gz" };
        let file = format!("murmur-{target}{ending}");
        let expected = release::checksum(&release.sums, &file)?;
        let archive = place.temporary("download");
        let actual = fetch::save(
            &self.address(Some(&version), &file),
            &file,
            self.limits.archive,
            &archive,
            |done, total| service.progress(Progress::Downloading { done, total }),
        )?
        .ok_or_else(|| UpdateError::NotFound {
            file: file.clone(),
            version: Some(version.clone()),
        })?;
        if release::hex(actual.as_ref()) != expected {
            return Err(UpdateError::Checksum(file));
        }

        let staged = place.temporary(&format!("new{}", std::env::consts::EXE_SUFFIX));
        let entry = format!("murmur-{target}/murmur{}", std::env::consts::EXE_SUFFIX);
        archive::unpack(&archive, &entry, self.limits.program, &staged)?;
        // Frees the space, which the swap may need.
        let _ = std::fs::remove_file(&archive);
        let reported = probe::version_of(&staged);
        if reported.as_ref() != Ok(&version) {
            return Err(UpdateError::NotRunnable {
                reason: match reported {
                    Ok(other) => format!("it reports the version {other}"),
                    Err(reason) => reason,
                },
                version: Some(version),
            });
        }
        place.activate(&staged, &version, &installed, service)?;
        Ok(Outcome::Changed {
            from: installed,
            to: version,
        })
    }

    /// Whether there is a version to go back to. Changes nothing.
    pub fn can_roll_back(&self) -> Result<(), UpdateError> {
        let place = Place::open(location::resolve(&self.program)?)?;
        match place.previous().exists() {
            true => Ok(()),
            false => Err(UpdateError::NoPrevious(place.previous().to_path_buf())),
        }
    }

    /// Swaps the program with the previous version, so that doing it twice
    /// returns to where it started. Needs no network and no [`Source`].
    pub fn roll_back(&self, service: &mut dyn Service) -> Result<Outcome, UpdateError> {
        let place = Place::open(location::resolve(&self.program)?)?;
        place.settle(service)?;
        if !place.previous().exists() {
            return Err(UpdateError::NoPrevious(place.previous().to_path_buf()));
        }
        let staged = place.temporary(&format!("back{}", std::env::consts::EXE_SUFFIX));
        swap::duplicate(place.previous(), &staged)
            .map_err(|error| UpdateError::file(&staged, &error))?;
        let version = probe::version_of(&staged).map_err(|reason| UpdateError::NotRunnable {
            version: None,
            reason,
        })?;
        let installed = self.installed(&place);
        // A crash can leave two copies of one version.
        let sum = |path| swap::checksum(path).map_err(|error| UpdateError::file(path, &error));
        if place.program().exists() && sum(place.program())? == sum(&staged)? {
            return Ok(Outcome::UpToDate(version));
        }
        place.activate(&staged, &version, &installed, service)?;
        Ok(Outcome::Changed {
            from: installed,
            to: version,
        })
    }

    /// The version on the disk. It differs from the running one when another
    /// update has just finished, or when the kept previous version is running.
    fn installed(&self, place: &Place) -> Version {
        probe::version_of(place.program()).unwrap_or_else(|_| self.current.clone())
    }

    fn configured(&self) -> Result<minisign_verify::PublicKey, UpdateError> {
        if self.source.base_url.trim().is_empty() {
            return Err(UpdateError::NotConfigured("the address of the releases"));
        }
        fetch::check_address(&self.source.base_url)?;
        release::parse_key(&self.source.public_key)
    }

    fn address(&self, version: Option<&Version>, file: &str) -> String {
        let base = self.source.base_url.trim().trim_end_matches('/');
        match version {
            Some(version) => format!("{base}/download/v{version}/{file}"),
            None => format!("{base}/latest/download/{file}"),
        }
    }

    fn release(&self, wanted: Option<&Version>) -> Result<Verified, UpdateError> {
        let key = self.configured()?;
        let get = |version: Option<&Version>, file: &str| {
            fetch::text(&self.address(version, file), file, self.limits.text)?.ok_or_else(|| {
                UpdateError::NotFound {
                    file: file.to_owned(),
                    version: version.cloned(),
                }
            })
        };
        let signed = release::Signed::parse(&get(wanted, release::SIGNATURE)?)?;
        // The claim only picks the address, so that a release published right
        // now cannot mix files of two versions. It is verified just below.
        let sums = get(Some(&signed.claimed), release::SUMS)?;
        let version = signed.verify(&key, &sums)?;
        match wanted {
            Some(wanted) if *wanted != version => Err(UpdateError::WrongVersion {
                wanted: wanted.clone(),
                signed: version,
            }),
            _ => Ok(Verified { version, sums }),
        }
    }
}

struct Verified {
    version: Version,
    sums: Vec<u8>,
}

/// The name of the build for this system, as in the names of the archives.
pub fn target() -> Option<&'static str> {
    if cfg!(all(
        target_os = "linux",
        target_env = "gnu",
        target_arch = "x86_64"
    )) {
        Some("x86_64-unknown-linux-gnu")
    } else if cfg!(all(
        target_os = "linux",
        target_env = "gnu",
        target_arch = "aarch64"
    )) {
        Some("aarch64-unknown-linux-gnu")
    } else if cfg!(all(target_os = "macos", target_arch = "x86_64")) {
        Some("x86_64-apple-darwin")
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Some("aarch64-apple-darwin")
    } else if cfg!(all(windows, target_arch = "x86_64")) {
        Some("x86_64-pc-windows-msvc")
    } else {
        None
    }
}
