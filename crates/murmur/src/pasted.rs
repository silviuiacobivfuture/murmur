//! Copies of shared files that `murmur paste` put on this machine's clipboard.

use std::{
    fs,
    path::Path,
    time::{Duration, SystemTime},
};

/// As long as the daemon keeps every clip. By then the clipboard has moved on.
const KEEP: Duration = Duration::from_secs(8 * 24 * 60 * 60);

/// The folder for one file, named after its contents.
pub(crate) fn name(hash: &[u8; 32]) -> String {
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_name(name: &str) -> bool {
    name.len() == 16 && name.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Deletes copies older than `KEEP`, except the ones in use. Whatever cannot be
/// deleted now is tried again at the next paste.
pub(crate) fn clean(folder: &Path, in_use: &[String], now: SystemTime) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        // Does not follow links, so nothing outside is ever deleted.
        let Ok(about) = entry.metadata() else {
            continue;
        };
        let age = about
            .modified()
            .ok()
            .and_then(|t| now.duration_since(t).ok());
        let is_old = age.is_some_and(|age| age > KEEP);
        if about.is_dir() && is_old && is_name(&name) && !in_use.contains(&name) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_old_copies_that_are_not_in_use_go() {
        let temp = tempfile::tempdir().unwrap();
        let (old, used) = (name(&[1; 32]), name(&[2; 32]));
        for folder in [old.as_str(), used.as_str(), "mine"] {
            fs::create_dir(temp.path().join(folder)).unwrap();
            fs::write(temp.path().join(folder).join("a.txt"), "x").unwrap();
        }
        let in_use = [used.clone()];
        let now = SystemTime::now();
        let left = || fs::read_dir(temp.path()).unwrap().count();
        clean(temp.path(), &in_use, now + KEEP / 2);
        assert_eq!(left(), 3);
        clean(temp.path(), &in_use, now + KEEP * 2);
        assert_eq!(left(), 2);
        assert!(!temp.path().join(&old).exists());
        clean(&temp.path().join("missing"), &in_use, now);
    }
}
