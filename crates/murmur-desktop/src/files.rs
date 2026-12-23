//! Careful file changes: whole files only, written beside the target and moved
//! into place.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::DesktopError;

/// Reads a file, or returns `None` if there is none.
pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, DesktopError> {
    match fs::read(path) {
        Ok(contents) => Ok(Some(contents)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(DesktopError::file(path, &error)),
    }
}

/// Creates or replaces a file. A linked file is changed where it really is, so
/// that dotfile managers keep working, and its permissions are kept.
pub(crate) fn write(path: &Path, contents: &[u8]) -> Result<(), DesktopError> {
    let failed = |error: &io::Error| DesktopError::file(path, error);
    let target = match fs::canonicalize(path) {
        Ok(target) => target,
        Err(error) if error.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(error) => return Err(failed(&error)),
    };
    let folder = target.parent().unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|error| failed(&error))?;
    file.write_all(contents).map_err(|error| failed(&error))?;
    let known = fs::metadata(&target).ok();
    if let Some(known) = &known {
        fs::set_permissions(file.path(), known.permissions()).map_err(|error| failed(&error))?;
    }
    file.as_file().sync_all().map_err(|error| failed(&error))?;
    // A file that appeared in the meantime is somebody else's.
    let moved = match known {
        Some(_) => file.persist(&target),
        None => file.persist_noclobber(&target),
    };
    moved.map_err(|error| failed(&error.error))?;
    Ok(())
}

/// Copies a file to a new name in `folder` and returns it.
pub(crate) fn back_up(path: &Path, folder: &Path) -> Result<PathBuf, DesktopError> {
    let contents = fs::read(path).map_err(|error| DesktopError::file(path, &error))?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    for number in 1u32.. {
        let backup = folder.join(format!("{name}.murmur-backup-{number}"));
        if backup.symlink_metadata().is_err() {
            write(&backup, &contents)?;
            return Ok(backup);
        }
    }
    Err(DesktopError::NotOurs(folder.join(name.as_ref())))
}
