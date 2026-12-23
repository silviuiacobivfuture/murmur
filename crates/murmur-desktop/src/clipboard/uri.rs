//! File lists as `text/uri-list`, the format file managers use.

use std::{
    ffi::OsString,
    os::unix::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode, percent_encode};

const ESCAPED: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'-')
    .remove(b'_')
    .remove(b'.')
    .remove(b'~');

pub(super) fn encode(path: &Path) -> String {
    format!(
        "file://{}",
        percent_encode(path.as_os_str().as_bytes(), ESCAPED)
    )
}

/// The local files in a list. Web links, files on other hosts, comments and
/// GNOME's leading `copy` or `cut` line are left out.
pub(super) fn decode(list: &[u8]) -> Vec<PathBuf> {
    list.split(|byte| matches!(byte, b'\n' | b'\r' | 0))
        .filter_map(|line| {
            let rest = line.strip_prefix(b"file://")?;
            let path = rest.strip_prefix(b"localhost").unwrap_or(rest);
            let path: Vec<u8> = percent_decode(path).collect();
            // An encoded null byte cannot be part of a real path.
            (path.starts_with(b"/") && !path.contains(&0))
                .then(|| PathBuf::from(OsString::from_vec(path)))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unusual_names_round_trip() {
        let odd = PathBuf::from(OsString::from_vec(b"/tmp/a b%#\n\xff\xc5\xbe.png".to_vec()));
        let encoded = encode(&odd);
        assert_eq!(encoded, "file:///tmp/a%20b%25%23%0A%FF%C5%BE.png");
        assert_eq!(decode(encoded.as_bytes()), [odd]);
    }

    #[test]
    fn keeps_only_local_files() {
        let list = b"copy\n# note\r\nfile:///a\r\nfile://localhost/b\r\nfile://nas/c\r\nhttps://x/y\r\nfile:///d%00e\r\n";
        assert_eq!(decode(list), [Path::new("/a"), Path::new("/b")]);
    }
}
