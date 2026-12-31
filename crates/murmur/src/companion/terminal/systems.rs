//! Windows for new agents on macOS and Windows, which have a way of their own.

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use super::{STARTED, quiet, which};
use crate::settings::Settings;

/// A file that the terminal runs needs no permission to control other programs. It
/// has nothing secret in it, and `murmur started` removes it.
pub(super) fn on_mac(murmur: &Path, id: &str) -> std::io::Result<()> {
    let file = script(id);
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let mut text = b"#!/bin/sh\nexec ".to_vec();
    text.extend(quoted(murmur));
    text.extend(format!(" {STARTED} {id}\n").as_bytes());
    std::fs::write(&file, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700))?;
    }
    let mut open = Command::new("/usr/bin/open");
    if let Some(chosen) = Settings::load().terminal {
        open.arg("-a").arg(chosen);
    }
    let status = quiet(open.arg(&file)).status()?;
    match status.success() {
        true => Ok(()),
        false => Err(std::io::Error::other(format!("open: {status}"))),
    }
}

/// Where the file for a start is on a Mac.
pub(crate) fn script(id: &str) -> PathBuf {
    let folder = murmur_cli::data_folder().join("windows");
    folder.join(format!("{id}.command"))
}

/// In single quotes, a shell takes everything as it is, except for a quote.
fn quoted(path: &Path) -> Vec<u8> {
    let path = path.as_os_str().as_encoded_bytes();
    let mut text = b"'".to_vec();
    for byte in path {
        match byte {
            b'\'' => text.extend(b"'\\''"),
            byte => text.push(*byte),
        }
    }
    text.push(b'\'');
    text
}

pub(super) fn on_windows(murmur: &Path, id: &str) -> std::io::Result<()> {
    let chosen = Settings::load().terminal;
    // It takes a semicolon for the end of a command, also in a path.
    let is_plain = !murmur.to_string_lossy().contains(';');
    if chosen.is_none()
        && is_plain
        && let Some(wt) = which("wt.exe")
    {
        let mut tab = Command::new(wt);
        tab.args(["-w", "-1", "new-tab", "--"]).arg(murmur);
        if quiet(tab.args([STARTED, id])).spawn().is_ok() {
            return Ok(());
        }
    }
    let mut console = Command::new(murmur);
    console.args([STARTED, id]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NEW_CONSOLE: u32 = 0x10;
        console.creation_flags(NEW_CONSOLE);
    }
    console.spawn().map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_stays_one_word_for_a_shell() {
        let quoted = |path: &str| String::from_utf8(quoted(Path::new(path))).unwrap_or_default();
        assert_eq!(quoted("/a b/$(x)"), "'/a b/$(x)'");
        assert_eq!(quoted("/it's"), "'/it'\\''s'");
    }
}
