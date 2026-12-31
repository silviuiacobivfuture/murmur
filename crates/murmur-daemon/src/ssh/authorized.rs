//! The one line that murmur adds to `~/.ssh/authorized_keys` for a new connection,
//! and takes out again. Not one byte of the other lines changes.

use std::{
    fs::{self, OpenOptions},
    io::{ErrorKind, Write},
    net::IpAddr,
    path::{Path, PathBuf},
};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use murmur_proto::SshProblem;

use crate::{DaemonError, start::letters};

const FILE: &str = "authorized_keys";
/// A copy that is being written. One can stay behind after a crash.
const COPY: &str = ".authorized_keys.murmur-";
/// Begins and ends every line of murmur.
const BEGIN: &str = "restrict,";
const MARK: &str = "murmur-temporary-";
const ID: usize = 32;
const MAX_BYTES: u64 = 4 * 1024 * 1024;
const TRIES: usize = 5;

/// Whether somebody could put more into the line with it.
pub(super) fn is_key(key: &str) -> bool {
    let Some(body) = key.strip_prefix("ssh-ed25519 ") else {
        return false;
    };
    let head = b"\0\0\0\x0bssh-ed25519\0\0\0\x20";
    STANDARD
        .decode(body)
        .is_ok_and(|bytes| bytes.len() == head.len() + 32 && bytes.starts_with(head))
}

/// `until` is what `expiry-time` takes, if the server knows that option.
pub(super) fn line(key: &str, from: IpAddr, until: Option<&str>, id: &str) -> String {
    let until = until.map_or(String::new(), |until| format!(",expiry-time=\"{until}\""));
    format!("{BEGIN}pty,from=\"{from}\"{until} {key} {MARK}{id}\n")
}

/// The ID in a line of murmur.
fn id_of(line: &[u8]) -> Option<&str> {
    let line = std::str::from_utf8(line).ok()?.strip_suffix('\n')?;
    let (_, id) = line.strip_prefix(BEGIN)?.rsplit_once(' ')?;
    let id = id.strip_prefix(MARK)?;
    let is_id = id.len() == ID && id.bytes().all(|byte| byte.is_ascii_hexdigit());
    is_id.then_some(id)
}

/// Everything but the lines of murmur that `is_gone` names.
fn without(content: &[u8], is_gone: impl Fn(&str) -> bool) -> Vec<u8> {
    let lines = content.split_inclusive(|byte| *byte == b'\n');
    let kept = lines.filter(|line| !id_of(line).is_some_and(&is_gone));
    kept.flatten().copied().collect()
}

fn path(home: &Path) -> PathBuf {
    home.join(".ssh").join(FILE)
}

/// Whether murmur may change the file. It leaves alone what another program looks
/// after.
pub(super) fn check(home: &Path) -> Result<(), SshProblem> {
    let managed = |path: &Path| Err(SshProblem::Managed(path.display().to_string()));
    for path in [home.join(".ssh"), path(home)] {
        let found = match fs::symlink_metadata(&path) {
            Ok(found) => found,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
            Err(_) => return managed(&path),
        };
        let is_right = found.is_dir() || (found.is_file() && found.len() <= MAX_BYTES);
        if !is_right || found.permissions().readonly() || has_more_names(&found) {
            return managed(&path);
        }
    }
    // The first line of murmur would come before a mark that must be first.
    match fs::read(path(home)) {
        Ok(content) if !content.starts_with(b"\xef\xbb\xbf") => Ok(()),
        _ => managed(&path(home)),
    }
}

/// The other names of a file would keep the old content.
fn has_more_names(found: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        found.is_file() && found.nlink() > 1
    }
    #[cfg(not(unix))]
    {
        let _ = found;
        false
    }
}

/// Puts a line first, since the last one may have no end.
pub(super) fn add(home: &Path, line: &str) -> Result<(), DaemonError> {
    let folder = home.join(".ssh");
    if !folder.try_exists()? {
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.recursive(true).create(&folder)?;
    }
    change(home, |content| [line.as_bytes(), content].concat())
}

pub(super) fn remove(home: &Path, is_gone: impl Fn(&str) -> bool) -> Result<(), DaemonError> {
    change(home, |content| without(content, &is_gone))
}

/// Replaces the file in one step, so that nobody ever reads half of it.
fn change(home: &Path, new: impl Fn(&[u8]) -> Vec<u8>) -> Result<(), DaemonError> {
    let path = path(home);
    for _ in 0..TRIES {
        let before = read(&path)?;
        let after = new(before.as_deref().unwrap_or_default());
        if after == before.as_deref().unwrap_or_default() {
            return Ok(());
        }
        check(home)?;
        let copy = home.join(".ssh").join(format!("{COPY}{}", letters::<8>()?));
        let written = write(&copy, &path, &after).and_then(|()| {
            // Somebody else may have changed it in the meantime.
            let is_same = read(&path)? == before;
            if is_same {
                fs::rename(&copy, &path)?;
            }
            Ok(is_same)
        });
        if !matches!(written, Ok(true)) {
            let _ = fs::remove_file(&copy);
        }
        if written? {
            return Ok(());
        }
    }
    Err(SshProblem::Busy.into())
}

fn read(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// Writes a copy that others can read as little as the file itself.
fn write(copy: &Path, original: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(copy)?;
    file.write_all(content)?;
    if let Ok(known) = fs::metadata(original) {
        #[cfg(unix)]
        file.set_permissions(known.permissions())?;
        #[cfg(not(unix))]
        let _ = known;
    }
    file.sync_all()
}

/// After a crash: takes out what is left of murmur.
pub(super) fn clean(home: &Path) -> Result<(), DaemonError> {
    let Ok(entries) = fs::read_dir(home.join(".ssh")) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if entry.file_name().to_string_lossy().starts_with(COPY) {
            fs::remove_file(entry.path())?;
        }
    }
    remove(home, |_| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str =
        "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH";
    const ONE: &str = "00112233445566778899aabbccddeeff";
    const TWO: &str = "ffeeddccbbaa99887766554433221100";

    fn from() -> IpAddr {
        "100.64.0.7".parse().unwrap()
    }

    #[test]
    fn only_a_plain_key_is_one() {
        assert!(is_key(KEY));
        for bad in [
            "",
            "ssh-ed25519 ",
            "ssh-ed25519 AAAA",
            "ssh-rsa AAAAC3NzaC1lZDI1NTE5AAAAIAcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcH",
            &format!("{KEY} x"),
            &format!("{KEY}\nssh-ed25519 AAAA"),
            &format!("command=\"x\" {KEY}"),
            &format!(" {KEY}"),
        ] {
            assert!(!is_key(bad), "{bad:?}");
        }
    }

    #[test]
    fn other_lines_keep_every_byte() {
        let odd = b"# mine\r\n\xff\xfe\n\nssh-rsa AAAA me@desk\n restrict,x murmur-temporary-1\n\
            restrict ssh-ed25519 AAAA murmur-temporary-00112233445566778899aabbccddeeff\n\
            ssh-ed25519 AAAA murmur-temporary-00112233445566778899aabbccddeeff\nlast without end";
        let home = tempfile::tempdir().unwrap();
        fs::create_dir(home.path().join(".ssh")).unwrap();
        for content in [&odd[..], b"", b"\n", b"\r\n"] {
            fs::write(path(home.path()), content).unwrap();
            for id in [ONE, TWO] {
                add(home.path(), &line(KEY, from(), Some("20300101"), id)).unwrap();
            }
            let both = fs::read(path(home.path())).unwrap();
            assert!(both.ends_with(content) && both.starts_with(b"restrict,pty,from=\"100.64"));
            remove(home.path(), |id| id == ONE).unwrap();
            let rest = fs::read(path(home.path())).unwrap();
            assert_eq!(
                rest,
                [line(KEY, from(), Some("20300101"), TWO).as_bytes(), content].concat()
            );
            clean(home.path()).unwrap();
            assert_eq!(fs::read(path(home.path())).unwrap(), content);
        }
    }

    #[cfg(unix)]
    #[test]
    fn modes_stay_and_new_files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let home = tempfile::tempdir().unwrap();
        let file = path(home.path());
        add(home.path(), &line(KEY, from(), None, ONE)).unwrap();
        assert_eq!((mode(file.parent().unwrap()), mode(&file)), (0o700, 0o600));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        clean(home.path()).unwrap();
        assert_eq!(mode(&file), 0o644);
    }

    #[cfg(unix)]
    #[test]
    fn what_another_program_looks_after_stays() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let home = tempfile::tempdir().unwrap();
        let ssh = home.path().join(".ssh");
        fs::create_dir(&ssh).unwrap();
        let store = home.path().join("store");
        fs::write(&store, "ssh-rsa AAAA\n").unwrap();
        let is_refused = || {
            let added = add(home.path(), &line(KEY, from(), None, ONE));
            matches!(added, Err(DaemonError::Ssh(SshProblem::Managed(_))))
        };
        symlink(&store, path(home.path())).unwrap();
        assert!(is_refused());
        fs::remove_file(path(home.path())).unwrap();
        fs::hard_link(&store, path(home.path())).unwrap();
        assert!(is_refused());
        fs::remove_file(path(home.path())).unwrap();
        fs::write(path(home.path()), "ssh-rsa AAAA\n").unwrap();
        fs::set_permissions(path(home.path()), fs::Permissions::from_mode(0o400)).unwrap();
        assert!(is_refused());
        assert_eq!(fs::read(&store).unwrap(), b"ssh-rsa AAAA\n");
        // No copy stays behind.
        assert_eq!(fs::read_dir(&ssh).unwrap().count(), 1);
    }
}
