//! Finds in a text what only programmers understand, and what must not leave
//! murmur. Works on words, without a model, so it always says the same.

use murmur_core::{Label, has_secret};

/// Names of products that are written like names in code.
const PRODUCTS: [&str; 16] = [
    "iphone",
    "ipad",
    "icloud",
    "whatsapp",
    "paypal",
    "youtube",
    "linkedin",
    "tiktok",
    "facebook",
    "mastercard",
    "wordpress",
    "woocommerce",
    "powerpoint",
    "ebay",
    "emag",
    "smartbill",
];
const FILE_ENDINGS: [&str; 34] = [
    "rs", "js", "ts", "tsx", "jsx", "mjs", "py", "go", "java", "kt", "php", "rb", "cs", "cpp",
    "css", "scss", "html", "json", "yml", "yaml", "toml", "sql", "sh", "ps1", "vue", "svelte",
    "swift", "lock", "env", "ini", "conf", "log", "xml", "diff",
];
const BRANCHES: [&str; 9] = [
    "feature/", "feat/", "fix/", "bugfix/", "hotfix/", "chore/", "release/", "origin/", "refs/",
];
const MARKS: [&str; 10] = ["`", "::", "=>", "()", "{}", "&&", "||", "==", "!=", "</"];

fn words(text: &str) -> impl Iterator<Item = &str> {
    let edge = |c: char| c.is_whitespace() || ".,;:!?()[]<>\"'„“”«»’‘*".contains(c);
    text.split_whitespace()
        .map(move |word| word.trim_matches(edge))
        .filter(|word| !word.is_empty())
}

/// What everybody in the project could read in Plane, but should not.
pub(super) fn private(text: &str) -> Option<&'static str> {
    if has_secret(text) {
        return Some("what looks like a password or key");
    }
    // Quotes and brackets around it hide neither.
    words(text).find_map(|word| {
        if is_address(word) {
            Some("the address of an agent")
        } else if is_path(word) {
            Some("a path on a computer")
        } else {
            None
        }
    })
}

/// `api@desk`. An e-mail address has a point after the @, and names have none.
fn is_address(word: &str) -> bool {
    let is_name = |part: &str| part.to_lowercase().parse::<Label>().is_ok();
    word.split_once('@')
        .is_some_and(|(agent, machine)| is_name(agent) && is_name(machine))
}

fn is_path(word: &str) -> bool {
    let bytes = word.as_bytes();
    let is_drive = bytes.first().is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(1) == Some(&b':')
        && matches!(bytes.get(2), Some(b'\\' | b'/'));
    let is_rooted = word
        .strip_prefix('/')
        .is_some_and(|rest| rest.trim_matches('/').contains('/') && !rest.starts_with('/'));
    let begins = ["~/", "../", "\\\\", "file://", "/home", "/tmp", "/etc"];
    is_drive || is_rooted || begins.iter().any(|one| word.starts_with(one))
}

/// The first thing that somebody outside the code would not understand.
pub(super) fn technical(text: &str) -> Option<&str> {
    // An address on the web is allowed, and full of such signs.
    let is_link = |word: &&str| word.contains("://") || word.starts_with("www.");
    if let Some(word) = words(text)
        .filter(|word| !is_link(word))
        .find(|w| is_code(w))
    {
        return Some(word);
    }
    // The marks may be at the edge of a word, where they were cut off.
    let mut all = text.split_whitespace().filter(|word| !is_link(word));
    all.find(|word| MARKS.iter().any(|mark| word.contains(mark)))
}

fn is_code(word: &str) -> bool {
    let lower = word.to_lowercase();
    let is_http = matches!(word, "POST" | "PUT" | "PATCH" | "DELETE" | "HTTP" | "HTTPS")
        || lower.starts_with("endpoint")
        || word.starts_with("./");
    is_http
        || word.split(['-', '/']).any(is_camel)
        || is_snake(word)
        || is_file(&lower)
        || is_hash(word)
        || BRANCHES
            .iter()
            .any(|one| lower.strip_prefix(one).is_some_and(|rest| !rest.is_empty()))
}

/// `PaymentService` and `getUser`, but not `iPhone` or `kWh`.
fn is_camel(word: &str) -> bool {
    let chars: Vec<_> = word.chars().collect();
    let turns = |pair: &[char]| pair[0].is_lowercase() && pair[1].is_uppercase();
    chars.len() >= 5
        && chars.windows(2).any(turns)
        && !PRODUCTS.contains(&word.to_lowercase().as_str())
}

fn is_snake(word: &str) -> bool {
    let chars: Vec<_> = word.chars().collect();
    let joins = |three: &[char]| {
        three[0].is_alphanumeric() && three[1] == '_' && three[2].is_alphanumeric()
    };
    chars.windows(3).any(joins)
}

fn is_file(lower: &str) -> bool {
    let has_ending = lower.rsplit_once('.').is_some_and(|(name, ending)| {
        name.chars().any(char::is_alphanumeric) && FILE_ENDINGS.contains(&ending)
    });
    // `.md` is also the end of web addresses in Moldova.
    let note = lower.strip_suffix(".md");
    has_ending || matches!(note, Some("readme" | "claude" | "changelog"))
}

/// A commit, such as `3f9ac21`. Numbers alone are orders or phones.
fn is_hash(word: &str) -> bool {
    let is_hex = |byte: u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
    (7..=64).contains(&word.len())
        && word.bytes().all(is_hex)
        && word.bytes().any(|byte| byte.is_ascii_digit())
        && word.bytes().any(|byte| byte.is_ascii_alphabetic())
}
