//! macOS: which program is in front, from what `lsappinfo` prints. The system's own list is
//! not renewed in a program without an event loop, so it is no help after a long transfer.

/// The number in a line such as `ASN:0x0-0x1c01c:`.
pub(super) fn number(line: &str) -> Option<u64> {
    let rest = line.trim().strip_prefix("ASN:")?;
    let (high, low) = rest.trim_end_matches(':').split_once('-')?;
    let read = |part: &str| u32::from_str_radix(part.strip_prefix("0x")?, 16).ok();
    Some(u64::from(read(high)?) << 32 | u64::from(read(low)?))
}

/// The value in a line such as `"CFBundleIdentifier"="com.apple.finder"`.
pub(super) fn value<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let line = text.lines().find_map(|line| {
        let (key, value) = line.trim().split_once('=')?;
        (key.trim_matches('"') == name).then_some(value)
    })?;
    Some(line.trim().trim_matches('"')).filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_in_front_is_found() {
        assert_eq!(number("ASN:0x0-0x1c01c:\n"), Some(0x1_c01c));
        assert_eq!(number("ASN:0x1-0x2:"), Some(0x1_0000_0002));
        assert_eq!(number("[ NULL ]"), None);
        let text = "\"CFBundleIdentifier\"=\"com.apple.finder\"\n\"LSDisplayName\"=\"Finder\"\n";
        assert_eq!(value(text, "CFBundleIdentifier"), Some("com.apple.finder"));
        assert_eq!(value(text, "LSDisplayName"), Some("Finder"));
        assert_eq!(value(text, "pid"), None);
    }
}
