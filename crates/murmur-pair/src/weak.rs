//! Passwords that anybody tries first. One password opens everything of a Human, so these
//! are refused. It does not say that all others are good.

/// In lower case and without spaces and signs, as `plain` leaves them. Each has at least
/// ten letters and digits, or one that repeats it does.
const COMMON: [&str; 60] = [
    "password",
    "passwort",
    "passord",
    "parola",
    "motdepasse",
    "contrasena",
    "admin",
    "administrator",
    "welcome",
    "willkommen",
    "bienvenue",
    "letmein",
    "iloveyou",
    "teamo",
    "sunshine",
    "princess",
    "football",
    "baseball",
    "basketball",
    "superman",
    "batman",
    "pokemon",
    "starwars",
    "dragon",
    "monkey",
    "master",
    "shadow",
    "michael",
    "jennifer",
    "computer",
    "internet",
    "samsung",
    "whatever",
    "trustno",
    "changeme",
    "secret",
    "default",
    "murmur",
    "claude",
    "anthropic",
    "qwerty",
    "qwertyuiop",
    "qwertz",
    "qwertzuiop",
    "azerty",
    "azertyuiop",
    "asdfghjkl",
    "zxcvbnm",
    "qazwsx",
    "qazwsxedc",
    "abcdef",
    "abcdefghij",
    "abc",
    "abcd",
    "test",
    "guest",
    "root",
    "login",
    "correcthorsebatterystaple",
    "hunter",
];

fn plain(password: &str) -> String {
    let lower = password.to_lowercase();
    lower.chars().filter(|one| one.is_alphanumeric()).collect()
}

/// `names` are those of the Human, the machines and the rooms.
pub fn is_common(password: &str, names: &[&str]) -> bool {
    let whole = plain(password);
    // Digits before and after a word do not make it a good one.
    let word = whole.trim_matches(|one: char| one.is_numeric());
    let is_run = |step: i64| {
        let codes: Vec<_> = whole.chars().map(|one| i64::from(u32::from(one))).collect();
        codes
            .windows(2)
            .filter(|two| two[1] - two[0] == step)
            .count()
            + 2
            >= codes.len()
    };
    let repeats =
        |part: &str| !part.is_empty() && !word.is_empty() && word.replace(part, "").is_empty();
    // Names one after the other are as easy to guess as one of them.
    let without_names = names.iter().fold(word.to_owned(), |rest, name| {
        let name = plain(name);
        match name.is_empty() {
            true => rest,
            false => rest.replace(&name, " "),
        }
    });
    word.chars().count() < 3 && whole.chars().count() < 16
        || is_run(0)
        || is_run(1)
        || is_run(-1)
        || COMMON.iter().any(|common| repeats(common))
        || !word.is_empty() && without_names.trim().is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_everybody_tries_first_is_refused() {
        for bad in [
            "password123",
            "Password-2026",
            "passwordpassword",
            "1234567890",
            "9876543210",
            "aaaaaaaaaaaa",
            "qwertyuiop",
            "Qwertz-12345",
            "studio-2026",
            "desk desk desk",
            "studio desk",
            "correct horse battery staple",
            "20262026",
            "abcdefghijkl",
        ] {
            assert!(is_common(bad, &["studio", "desk"]), "{bad}");
        }
    }

    #[test]
    fn several_words_are_fine() {
        for good in [
            "correct horse battery",
            "a desk in my studio",
            "zebra-lamp-42-river",
            "k7#Vq9!xLm2p",
        ] {
            assert!(!is_common(good, &["studio", "desk"]), "{good}");
        }
    }
}
