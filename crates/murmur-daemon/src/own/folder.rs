//! Where the group is kept.

use std::path::PathBuf;

use super::FOLDER;
use crate::{DaemonError, house::House, hub::now, profile::Profile};

fn root(house: &House) -> PathBuf {
    house.folder.join(FOLDER)
}

pub(super) fn new(house: &House) -> PathBuf {
    root(house).join(format!("{:013}", now()))
}

/// The newest one that is complete. What is left of others is deleted.
pub(super) fn kept(house: &House) -> Result<Option<PathBuf>, DaemonError> {
    let root = root(house);
    if !root.try_exists()? {
        return Ok(None);
    }
    let mut folders = Vec::new();
    for entry in std::fs::read_dir(&root)? {
        folders.push(entry?.path());
    }
    folders.sort();
    let mut kept = None;
    for folder in folders.into_iter().rev() {
        let profile = Profile::open(&folder)?;
        profile.finish_erasing()?;
        // One that cannot be read is an error, and not one that is not there.
        match profile.enrolment()? {
            Some(_) if kept.is_none() => kept = Some(folder),
            _ => std::fs::remove_dir_all(&folder)?,
        }
    }
    Ok(kept)
}
