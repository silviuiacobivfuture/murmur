//! Recognises what looks like a password or token, so that screens can hide it
//! at first. It cannot find all of them, and hides too much rather than too
//! little. Also what goes to other programs is checked with it.

/// How tokens of known services begin, and how much follows at least.
const PREFIXES: [(&str, usize); 26] = [
    ("sk-", 16),
    ("sk_live_", 10),
    ("rk_live_", 10),
    ("sk_test_", 10),
    ("whsec_", 16),
    ("ghp_", 20),
    ("gho_", 20),
    ("ghu_", 20),
    ("ghs_", 20),
    ("ghr_", 20),
    ("github_pat_", 20),
    ("glpat-", 16),
    ("xoxa-", 10),
    ("xoxb-", 10),
    ("xoxp-", 10),
    ("xoxs-", 10),
    ("xapp-", 10),
    ("AKIA", 16),
    ("ASIA", 16),
    ("AIza", 30),
    ("ya29.", 20),
    ("npm_", 30),
    ("pypi-", 30),
    ("hf_", 30),
    ("SG.", 30),
    ("tskey-", 10),
];

/// The ends of names that hold a secret.
const NAMES: [&str; 12] = [
    "password",
    "passwd",
    "passphrase",
    "secret",
    "token",
    "api_key",
    "apikey",
    "api-key",
    "access_key",
    "secret_key",
    "private_key",
    "credential",
];
const LONGEST_NAME: usize = 11;
/// Shorter values are more often something else.
const SHORTEST: usize = 6;
/// Looks no further for the end of a value or an address.
const FAR: usize = 256;

pub fn has_secret(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if !is_token(bytes[at]) {
            if is_login(bytes, at) {
                return true;
            }
            at += 1;
            continue;
        }
        let length = bytes[at..].iter().take_while(|byte| is_token(**byte));
        let end = at + length.count();
        let word = &bytes[at..end];
        if is_known_token(word) || is_named_secret(word, &bytes[end..]) {
            return true;
        }
        at = end;
    }
    text.contains("PRIVATE KEY-----")
}

fn is_token(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.')
}

fn is_known_token(word: &[u8]) -> bool {
    // After an option, as in `--key=` or `-k`, a token begins on its own.
    let known = |(prefix, least): &(&str, usize)| {
        let rest = word.strip_prefix(prefix.as_bytes());
        rest.is_some_and(|rest| {
            rest.len() >= *least && rest.iter().any(|byte| byte.is_ascii_digit())
        })
    };
    // A signed web token has three parts, and the first is an object.
    let is_signed = word.starts_with(b"eyJ")
        && word.len() >= 40
        && word.iter().filter(|byte| **byte == b'.').count() == 2;
    is_signed || PREFIXES.iter().any(known)
}

/// `name=value`, `"name": "value"`, `--name value` and `Bearer value`.
fn is_named_secret(word: &[u8], after: &[u8]) -> bool {
    let after = &after[..after.len().min(FAR)];
    if word.eq_ignore_ascii_case(b"bearer") {
        return value(after).len() >= 16;
    }
    let tail = &word[word.len().saturating_sub(LONGEST_NAME + 1)..];
    let mut tail = tail.to_ascii_lowercase();
    // One plural is enough for `credentials` and `tokens`.
    if tail.last() == Some(&b's') {
        tail.pop();
    }
    if !NAMES.iter().any(|name| tail.ends_with(name.as_bytes())) {
        return false;
    }
    let sign = after
        .iter()
        .position(|byte| !matches!(byte, b' ' | b'"' | b'\'' | b'\\' | b'`'));
    let sign = sign.unwrap_or(after.len());
    let (is_tight, given) = match after.get(sign) {
        Some(b'=' | b':') => {
            let rest = &after[sign + 1..];
            let is_tight = rest.first().is_some_and(|byte| !byte.is_ascii_whitespace());
            (is_tight, rest)
        }
        _ if word.starts_with(b"--") => (true, after),
        _ => return false,
    };
    let is_quoted = given
        .iter()
        .find(|byte| !matches!(byte, b' ' | b'\\'))
        .is_some_and(|byte| matches!(byte, b'"' | b'\''));
    let value = value(given);
    if value.len() < SHORTEST || matches!(value[0], b'$' | b'{' | b'<' | b'(' | b'&' | b'-') {
        return false;
    }
    // Source code is full of `token: Token` and `secret = next()`.
    let is_word = |byte: &u8| byte.is_ascii_alphabetic() || b"_:.()<>&*[]?!".contains(byte);
    is_tight || is_quoted || !value.iter().all(is_word)
}

fn value(after: &[u8]) -> &[u8] {
    let begins = |byte: &u8| !matches!(byte, b' ' | b'"' | b'\'' | b'\\' | b'`' | b'\n');
    let start = after.iter().position(begins).unwrap_or(after.len());
    let rest = &after[start..];
    let ends = |byte: &u8| byte.is_ascii_whitespace() || b"\"'`,;\\".contains(byte);
    &rest[..rest.iter().position(ends).unwrap_or(rest.len())]
}

/// `://name:password@`, seen from its first colon.
fn is_login(bytes: &[u8], at: usize) -> bool {
    let Some(rest) = bytes[at..].strip_prefix(b"://") else {
        return false;
    };
    let rest = &rest[..rest.len().min(FAR)];
    let ends = |byte: &u8| byte.is_ascii_whitespace() || b"/\"'<>`".contains(byte);
    let host = &rest[..rest.iter().position(ends).unwrap_or(rest.len())];
    let Some(login) = host.iter().rposition(|byte| *byte == b'@') else {
        return false;
    };
    let password = host[..login].iter().position(|byte| *byte == b':');
    password.is_some_and(|colon| colon + 1 < login && host[colon + 1] != b'$')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_recognised() {
        let long = "a1".repeat(20);
        for text in [
            format!("export KEY={}{long}", "ghp_"),
            format!("{}{long}", "sk-ant-"),
            format!("{}IOSFODNN7EXAMPLE", "AKIA"),
            format!("Authorization: Bearer {long}"),
            format!("eyJ{long}.{long}.{long}"),
            "DB_PASSWORD=correcthorse".into(),
            r#"{"api_key": "abcdefgh"}"#.into(),
            r#"{\"token\": \"abcdefgh\"}"#.into(),
            "password: correct-horse-1".into(),
            "tool --token abcdefgh".into(),
            "postgres://ann:geheim@desk/db".into(),
            format!("-----BEGIN {}-----", "OPENSSH PRIVATE KEY"),
        ] {
            assert!(has_secret(&text), "{text}");
        }
    }

    #[test]
    fn ordinary_text_is_not_hidden() {
        for text in [
            "",
            "The password was changed.",
            "fn check(token: Token, secret: &Secret) -> bool",
            "let token = next_token();",
            "PASSWORD=$PASSWORD",
            "https://example.com/a:b@c",
            "git@example.com:ann/app.git",
            "sk-learn and hf_hub",
            "max_tokens: 4096",
            "é password",
        ] {
            assert!(!has_secret(text), "{text}");
        }
    }
}
