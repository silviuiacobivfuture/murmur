//! Takes the program out of a release archive. Only the one expected entry is
//! read, and it goes to a path chosen here, so names and links in the archive
//! cannot reach other files.

use std::{
    fs::{File, OpenOptions},
    io::{self, Read},
    path::Path,
};

use crate::UpdateError;

fn broken(error: &io::Error) -> UpdateError {
    UpdateError::Archive(error.to_string())
}

fn missing(entry: &str) -> UpdateError {
    UpdateError::Archive(format!("it has no file {entry}"))
}

fn write(source: &mut dyn Read, limit: u64, to: &Path) -> Result<(), UpdateError> {
    let failed = |error: &io::Error| UpdateError::file(to, error);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o755);
    let mut output = options.open(to).map_err(|error| failed(&error))?;
    // Read errors mean a bad archive and write errors a bad disk, so the two
    // are kept apart.
    let mut buffer = vec![0; 64 * 1024];
    let mut done = 0;
    loop {
        let count = source.read(&mut buffer).map_err(|error| broken(&error))?;
        if count == 0 {
            break;
        }
        done += count as u64;
        if done > limit {
            return Err(UpdateError::TooLarge {
                file: "the unpacked program".into(),
                limit,
            });
        }
        let part = buffer.get(..count).unwrap_or_default();
        io::Write::write_all(&mut output, part).map_err(|error| failed(&error))?;
    }
    // It must be on the disk before it replaces a working program.
    output.sync_all().map_err(|error| failed(&error))
}

fn open(archive: &Path) -> Result<File, UpdateError> {
    File::open(archive).map_err(|error| UpdateError::file(archive, &error))
}

#[cfg(any(not(windows), test))]
pub(crate) fn from_tar(
    archive: &Path,
    entry: &str,
    limit: u64,
    to: &Path,
) -> Result<(), UpdateError> {
    // Other entries are unpacked in passing, so they count too.
    let whole = limit.saturating_add(16 * 1024 * 1024);
    let reader = flate2::read::GzDecoder::new(open(archive)?).take(whole);
    let mut tar = tar::Archive::new(reader);
    for item in tar.entries().map_err(|error| broken(&error))? {
        let mut item = item.map_err(|error| broken(&error))?;
        if item.path_bytes() != entry.as_bytes() {
            continue;
        }
        if !item.header().entry_type().is_file() {
            return Err(UpdateError::Archive(format!("{entry} is not a plain file")));
        }
        return write(&mut item, limit, to);
    }
    Err(missing(entry))
}

#[cfg(any(windows, test))]
pub(crate) fn from_zip(
    archive: &Path,
    entry: &str,
    limit: u64,
    to: &Path,
) -> Result<(), UpdateError> {
    use zip::result::ZipError;
    let failed = |error: ZipError| match error {
        ZipError::FileNotFound => missing(entry),
        other => UpdateError::Archive(other.to_string()),
    };
    let mut zip = zip::ZipArchive::new(open(archive)?).map_err(failed)?;
    let mut item = zip.by_name(entry).map_err(failed)?;
    if !item.is_file() || item.is_symlink() {
        return Err(UpdateError::Archive(format!("{entry} is not a plain file")));
    }
    write(&mut item, limit, to)
}

#[cfg(not(windows))]
pub(crate) use from_tar as unpack;
#[cfg(windows)]
pub(crate) use from_zip as unpack;

#[cfg(test)]
mod tests;
