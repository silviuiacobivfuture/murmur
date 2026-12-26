//! Turns a name chosen by another machine into a safe new file.

use std::{
    fs::{File, OpenOptions},
    io::ErrorKind,
    path::{Path, PathBuf},
};

use murmur_core::is_hidden;

use crate::StoreError;

/// Leaves room for a number within the common 255-byte limit.
const MAX_BYTES: usize = 200;
const MAX_COPIES: u32 = 10_000;

/// Creates a new file, adding a number if the name is taken. It opens with
/// `create_new`, so it follows no symbolic link and replaces nothing.
pub(crate) fn unused_path(folder: &Path, name: &str) -> Result<(PathBuf, File), StoreError> {
    let name = safe(name);
    let (stem, extension) = match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => (stem, format!(".{extension}")),
        _ => (name.as_str(), String::new()),
    };
    for copy in 0..MAX_COPIES {
        let path = folder.join(match copy {
            0 => name.clone(),
            copy => format!("{stem} ({copy}){extension}"),
        });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(StoreError::Io(format!("too many files are named {name}")))
}

/// As `unused_path`, for a folder. It is empty.
pub(crate) fn unused_folder(folder: &Path, name: &str) -> Result<PathBuf, StoreError> {
    let name = safe(name);
    for copy in 0..MAX_COPIES {
        let path = folder.join(match copy {
            0 => name.clone(),
            copy => format!("{name} ({copy})"),
        });
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(path),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error.into()),
        }
    }
    Err(StoreError::Io(format!("too many folders are named {name}")))
}

/// The name of something inside a folder, on this system. Names such as `.git`
/// mean something there, so they stay. `None` if it is not one name.
pub(crate) fn portable(name: &str) -> Option<String> {
    if matches!(name, "" | "." | "..") || name.contains(['/', '\0']) {
        return None;
    }
    if !cfg!(windows) {
        return Some(name.into());
    }
    Some(on_windows(name))
}

/// Windows has more characters and names that a file cannot have.
fn on_windows(name: &str) -> String {
    let allowed = |c: char| match c {
        '<' | '>' | ':' | '"' | '|' | '?' | '*' | '\\' => '_',
        c if c.is_control() => '_',
        c => c,
    };
    let mut name: String = name.chars().map(allowed).collect();
    if name.ends_with(['.', ' ']) {
        name.push('_');
    }
    match is_device(name.split('.').next().unwrap_or_default().trim_end()) {
        true => format!("_{name}"),
        false => name,
    }
}

/// Keeps the last path component, without characters or names that are special
/// on any supported system.
fn safe(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut clean = String::new();
    for c in last.chars() {
        // Direction overrides can disguise an extension.
        let hidden = is_hidden(c) || matches!(c, '\u{200c}' | '\u{200d}');
        let special = c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*');
        let c = if special { '_' } else { c };
        if !hidden && clean.len() + c.len_utf8() <= MAX_BYTES {
            clean.push(c);
        }
    }
    // Leading dots hide a file; Windows ignores trailing dots and spaces.
    let clean = clean
        .trim()
        .trim_start_matches('.')
        .trim_end_matches(['.', ' ']);
    let stem = clean.split('.').next().unwrap_or_default().trim_end();
    if clean.is_empty() {
        "file".into()
    } else if is_device(stem) {
        format!("_{clean}")
    } else {
        clean.into()
    }
}

/// Windows treats these names as devices, whatever their extension.
fn is_device(stem: &str) -> bool {
    let stem = stem.to_ascii_uppercase();
    let numbered = |prefix| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && n != "0" && n.chars().all(|c| c.is_ascii_digit()))
    };
    matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hostile_names_become_harmless() {
        let cases = [
            ("report.pdf", "report.pdf"),
            ("../../.ssh/authorized_keys", "authorized_keys"),
            (r"C:\Windows\evil.dll", "evil.dll"),
            (".bashrc", "bashrc"),
            ("..", "file"),
            ("", "file"),
            ("a/", "file"),
            ("a\0b\nc.txt", "a_b_c.txt"),
            ("nul.txt", "_nul.txt"),
            ("com1", "_com1"),
            ("company.txt", "company.txt"),
            ("photo\u{202e}gpj.exe", "photogpj.exe"),
            ("a\u{61c}b\u{ad}\u{206f}\u{e0041}.txt", "ab.txt"),
            ("trailing. . ", "trailing"),
        ];
        for (name, expected) in cases {
            assert_eq!(safe(name), expected, "{name:?}");
        }
        assert!(safe(&"é".repeat(500)).len() <= MAX_BYTES);
    }

    #[test]
    fn names_inside_a_folder_stay_as_they_are_where_possible() {
        for bad in ["", ".", "..", "a/b", "a\0"] {
            assert_eq!(portable(bad), None, "{bad:?}");
        }
        assert_eq!(portable(".git").as_deref(), Some(".git"));
        let cases = [
            (".env", ".env"),
            ("a:b", "a_b"),
            (r"..\x", ".._x"),
            ("nul.txt", "_nul.txt"),
            ("end.", "end._"),
        ];
        for (name, expected) in cases {
            assert_eq!(on_windows(name), expected, "{name:?}");
        }
    }
}
