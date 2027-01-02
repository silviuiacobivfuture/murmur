//! Other hotkeys for a machine, one field for each.

use murmur_proto::{LocalAsk, LocalKey, Request};

/// What each does, as the program names it and as the Human reads it.
pub(super) const NAMES: [(&str, &str); 4] = [
    ("copy", "Copy"),
    ("add", "Add files"),
    ("paste", "Paste"),
    ("window", "Open murmur"),
];

/// The keys of now, in the order of the fields.
pub(super) fn now(old: &[LocalKey]) -> [String; 4] {
    NAMES.map(|(action, _)| {
        let found = old.iter().find(|one| one.action == action);
        found.map_or(String::new(), |one| one.keys.clone())
    })
}

/// What is asked of the machine, or what is wrong with what was typed.
pub(super) fn ready(typed: &[String; 4], old: &[LocalKey]) -> Result<Request, String> {
    let keys = typed.each_ref().map(|one| one.trim());
    let mut used: Vec<_> = keys
        .iter()
        .filter(|one| !one.is_empty())
        .map(|one| one.to_lowercase().replace(char::is_whitespace, ""))
        .collect();
    let count = used.len();
    used.sort();
    used.dedup();
    if used.len() < count {
        return Err("These keys are used twice".into());
    }
    if now(old) == keys {
        return Err("Nothing was changed".into());
    }
    let [copy, add, paste, window] =
        keys.map(|one| Some(one.to_owned()).filter(|one| !one.is_empty()));
    Ok(Request::Local(LocalAsk::InstallKeys {
        copy,
        add,
        paste,
        window,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(action: &str, keys: &str) -> LocalKey {
        LocalKey {
            action: action.into(),
            keys: keys.into(),
        }
    }

    #[test]
    fn keys_are_sent_once_each_and_only_if_they_differ() {
        let old = [key("copy", "Super+Shift+C"), key("window", "F9")];
        let typed = now(&old);
        assert_eq!(typed, ["Super+Shift+C", "", "", "F9"]);
        assert_eq!(ready(&typed, &old), Err("Nothing was changed".into()));

        let twice = ["F8", "", "f8 ", ""].map(String::from);
        let wrong = Err("These keys are used twice".into());
        assert_eq!(ready(&twice, &old), wrong);

        let other = ["F7", "", " F8 ", "F9"].map(String::from);
        let expected = Request::Local(LocalAsk::InstallKeys {
            copy: Some("F7".into()),
            add: None,
            paste: Some("F8".into()),
            window: Some("F9".into()),
        });
        assert_eq!(ready(&other, &old), Ok(expected));
    }
}
