//! Copies of shared files that a paste put on this machine's clipboard.

use std::{
    fs,
    path::{Component, Path, PathBuf},
    time::{Duration, SystemTime},
};

/// As long as the daemon keeps every clip. By then the clipboard has moved on.
const KEEP: Duration = Duration::from_secs(8 * 24 * 60 * 60);

/// The folder for one file, named after its contents.
pub(crate) fn name(hash: &[u8; 32]) -> String {
    hash[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The copy an earlier paste left in `folder`, if there is one. Another machine
/// chose the name. As a path it could lead to any file on this machine, which
/// would then be on the clipboard, so only a plain name is looked for.
pub(crate) fn known(folder: &Path, name: &str, is_folder: bool) -> Option<PathBuf> {
    let mut parts = Path::new(name).components();
    let is_plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(part)), None) if part == name
    );
    let path = folder.join(name);
    // Does not follow links.
    let is_there = || {
        fs::symlink_metadata(&path).is_ok_and(|about| match is_folder {
            true => about.is_dir(),
            false => about.is_file(),
        })
    };
    (is_plain && is_there()).then_some(path)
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
        // Left by a power cut while something was being written.
        if in_use.contains(&name) {
            clean_unfinished(&entry.path());
        }
        if about.is_dir() && is_old && is_name(&name) && !in_use.contains(&name) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

fn clean_unfinished(folder: &Path) {
    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".murmur-") && name.ends_with(".part") {
            let path = entry.path();
            // Whichever of the two it is.
            let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_from_another_machine_never_leads_out_of_the_folder() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join(name(&[1; 32]));
        fs::create_dir(&folder).unwrap();
        let secret = temp.path().join("secret");
        fs::write(&secret, "x").unwrap();
        fs::write(folder.join("a.txt"), "x").unwrap();
        assert_eq!(known(&folder, "a.txt", false), Some(folder.join("a.txt")));
        assert_eq!(known(&folder, "a.txt", true), None);
        assert_eq!(known(&folder, "b.txt", false), None);
        fs::create_dir(folder.join("project")).unwrap();
        assert_eq!(
            known(&folder, "project", true),
            Some(folder.join("project"))
        );
        let absolute = secret.to_string_lossy();
        for bad in [&*absolute, "../secret", "./../secret", "a.txt/", "..", ""] {
            assert_eq!(known(&folder, bad, false), None, "{bad:?}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&secret, folder.join("link")).unwrap();
            assert_eq!(known(&folder, "link", false), None);
        }
    }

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
