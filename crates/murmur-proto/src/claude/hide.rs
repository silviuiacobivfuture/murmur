//! Takes keys out of what is shown.

/// Stands for a key that is there and is not shown.
pub const KEY_MASK: &str = "•••";
/// In the name of an option or a variable. Its value is then hidden.
const KEY_WORDS: [&str; 8] = [
    "key",
    "token",
    "secret",
    "password",
    "passwd",
    "auth",
    "credential",
    "bearer",
];

fn names_a_key(name: &str) -> bool {
    let name = name.to_lowercase();
    KEY_WORDS.iter().any(|word| name.contains(word))
}

/// A long word of letters and digits without any sense, as most keys are.
fn looks_like_a_key(word: &str) -> bool {
    let is_sign = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    word.len() >= 24
        && word.chars().all(is_sign)
        && word.chars().any(|c| c.is_ascii_digit())
        && word.chars().any(|c| c.is_ascii_alphabetic())
}

/// Arguments without the keys in them. A key can stand after an option such as `--api-key`, or
/// in an address.
pub fn hide_keys(args: &[String]) -> Vec<String> {
    let mut is_next = false;
    let hide = |arg: &String| {
        let is_option = arg.starts_with('-');
        if std::mem::take(&mut is_next) && !is_option {
            return KEY_MASK.to_owned();
        }
        if let Some((name, _)) = arg.split_once('=').filter(|(name, _)| names_a_key(name)) {
            return format!("{name}={KEY_MASK}");
        }
        is_next = is_option && names_a_key(arg);
        match arg.contains("://") {
            true => hide_in_url(arg),
            false if looks_like_a_key(arg) => KEY_MASK.to_owned(),
            false => arg.clone(),
        }
    };
    args.iter().map(hide).collect()
}

/// Without a password before the host, without all values after the question mark, and without
/// parts of the path that look like a key.
pub(super) fn hide_in_url(url: &str) -> String {
    let (start, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (format!("{scheme}://"), rest),
        None => (String::new(), url),
    };
    let rest = rest.split('#').next().unwrap_or_default();
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (host, path) = path
        .split_once('/')
        .map_or((path, None), |(host, path)| (host, Some(path)));
    let host = match host.rsplit_once('@') {
        Some((_, host)) => format!("{KEY_MASK}@{host}"),
        None => host.to_owned(),
    };
    let mut shown = start + &host;
    if let Some(path) = path {
        let parts = path.split('/').map(|part| match looks_like_a_key(part) {
            true => KEY_MASK,
            false => part,
        });
        shown = shown + "/" + &parts.collect::<Vec<_>>().join("/");
    }
    if !query.is_empty() {
        let values = query.split('&').map(|pair| match pair.split_once('=') {
            Some((name, _)) => format!("{name}={KEY_MASK}"),
            None => KEY_MASK.to_owned(),
        });
        shown = shown + "?" + &values.collect::<Vec<_>>().join("&");
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split(' ').map(Into::into).collect()
    }

    #[test]
    fn no_key_is_shown() {
        for (typed, shown) in [
            ("-y shop-mcp --api-key abc", "-y shop-mcp --api-key •••"),
            ("--token=abc --port 80", "--token=••• --port 80"),
            ("API_KEY=abc run", "API_KEY=••• run"),
            ("--key --verbose run", "--key --verbose run"),
            ("run sk1234567890abcdefghijklmnop", "run •••"),
            (
                "https://me:pw@shop.example/v1?key=abc&x",
                "https://•••@shop.example/v1?key=•••&•••",
            ),
            (
                "https://shop.example/s/a1b2c3d4e5f6a7b8c9d0e1f2/mcp",
                "https://shop.example/s/•••/mcp",
            ),
            (
                "-y @shop/server-files ~/code",
                "-y @shop/server-files ~/code",
            ),
        ] {
            assert_eq!(hide_keys(&words(typed)).join(" "), shown);
        }
    }
}
