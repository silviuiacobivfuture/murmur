//! Where each setting is, for the tabs, the links and the search.

use murmur_proto::{GUIDE, NewsKind};

use crate::icons;

/// The id, the icon and the title of each tab. The page has the same.
pub const TABS: [(&str, &str, &str); 6] = [
    ("general", icons::GEAR, "General"),
    ("notifications", icons::BELL_RINGING, "Notifications"),
    ("access", icons::LOCK, "Access"),
    ("agents", icons::ROBOT, "Agents"),
    ("tasks", icons::CHECK_SQUARE, "Tasks"),
    // Its ID is from before 0.8, and links have it.
    ("advanced", icons::DESKTOP, "This machine"),
];

/// A setting, the part that it is in, and other words for it.
pub struct Place {
    pub part: &'static str,
    pub title: String,
    words: &'static str,
}

/// Each part with its tab.
const PARTS: [(&str, usize); 22] = [
    ("guide", 0),
    ("window", 0),
    ("news", 1),
    ("popups", 1),
    ("boxes", 1),
    ("place", 1),
    ("progress", 1),
    ("sounds", 1),
    ("quiet", 1),
    ("password", 2),
    ("nets", 2),
    ("web", 2),
    ("texts", 3),
    ("starts", 3),
    ("router", 3),
    ("logs", 3),
    ("defaults", 3),
    ("plane", 4),
    ("hotkeys", 5),
    ("version", 5),
    ("sending", 5),
    ("backup", 5),
];

/// Titles as they are on the screen. The page has the same.
const PLACES: [(&str, &str, &str); 49] = [
    ("guide", "First steps", "guide setup start begin help"),
    ("guide", GUIDE, "first steps"),
    ("window", "Theme", "dark light system colours look"),
    ("window", "Window", "place edge middle"),
    ("window", "Layout", "herdr panes side by side"),
    ("window", "Save files to", "download folder"),
    ("window", "Keys of one letter", "keyboard shortcuts speak"),
    ("version", "Version", "update number"),
    ("version", "Start murmur at login", "autostart boot begin"),
    (
        "version",
        "Program for new agents",
        "terminal kitty window start",
    ),
    (
        "version",
        "History and files",
        "storage keep delete old messages days limit disk space",
    ),
    (
        "popups",
        "Pop-ups",
        "notifications simple buttons allow deny off",
    ),
    (
        "boxes",
        "Look of the boxes",
        "notification style own system",
    ),
    ("boxes", "Who shows the boxes", "notification style desktop"),
    (
        "place",
        "Place on the screen",
        "notification position corner edge move",
    ),
    ("place", "Notification boxes", "position corner place"),
    ("place", "See it on the screen", "test sample try"),
    (
        "progress",
        "Progress of files",
        "copy download paste speed stop",
    ),
    (
        "progress",
        "Card with the progress",
        "copy download paste speed time",
    ),
    ("progress", "Badge beside the pointer", "cursor mouse copy"),
    ("sounds", "Sounds", "on off mute play"),
    ("sounds", "Pause sounds", "mute silence"),
    ("sounds", "Machine that plays", "speaker"),
    ("sounds", "Volume", "loud quiet speaker"),
    ("quiet", "Quiet hours", "night silence sleep"),
    ("quiet", "No sound while I look at murmur", "front silence"),
    (
        "password",
        "Password",
        "change forgot log in login security",
    ),
    (
        "password",
        "Your machines",
        "remove rooms find add computer",
    ),
    ("password", "Log out", "security"),
    (
        "nets",
        "Nets",
        "networks of your machines and rooms, new tailscale headscale tailnet switch rename remove \
         found add ignore trust move back preview",
    ),
    ("web", "Web page", "phone browser address"),
    (
        "web",
        "Open the page on a phone",
        "mobile address code device sign in",
    ),
    ("web", "Signed-in devices", "phone end remove sign out"),
    ("web", "Served by", "page machine move never"),
    ("texts", "Text for all agents", "instructions prompt rules"),
    (
        "starts",
        murmur_proto::START_WINDOWS,
        "headless background start claude desktop spawn",
    ),
    ("router", "Messages without an address", "router find agent"),
    (
        "router",
        "Always show me who gets a message first",
        "route send ask",
    ),
    (
        "logs",
        "Agents may read the log",
        "logs records errors system permission",
    ),
    ("defaults", "Defaults for new rooms", "default PIN security"),
    ("defaults", "Default PIN", "security room"),
    ("plane", "Tasks and Plane", "checks gates asdlc"),
    ("plane", "Plane", "connect project address key account"),
    ("hotkeys", "Hotkeys", "keyboard shortcuts copy paste keys"),
    ("hotkeys", "Keys in a stream", "Moonlight hotkeys"),
    (
        "sending",
        "Faster sending",
        "speed slow network poor connection",
    ),
    ("backup", "Backup", "save copy export file password"),
    (
        "backup",
        "Automatic backups",
        "each day folder copies other machines",
    ),
    (
        "backup",
        "Restore",
        "bring back new computer import disk broken",
    ),
];

pub fn tab_of(part: &str) -> Option<usize> {
    let tab = TABS.iter().position(|(id, ..)| *id == part);
    tab.or_else(|| Some(PARTS.iter().find(|(id, _)| *id == part)?.1))
}

/// The settings that have all of these words, titles before other words.
pub fn find(wanted: &str) -> Vec<Place> {
    let wanted = wanted.to_lowercase();
    let wanted: Vec<_> = wanted.split_whitespace().collect();
    let begin = wanted.join(" ");
    let fixed = PLACES.iter().map(|(part, title, words)| Place {
        part,
        title: (*title).to_owned(),
        words,
    });
    let news = NewsKind::ALL.into_iter().map(|news| Place {
        part: "news",
        title: news.title().to_owned(),
        words: "notification pop-up popup sound",
    });
    let has = |text: &str| wanted.iter().all(|word| text.to_lowercase().contains(word));
    let all = fixed.chain(news);
    let mut found: Vec<_> = all
        .filter(|place| has(&format!("{} {}", place.title, place.words)))
        .collect();
    // As on the page.
    found.sort_by_key(|place| match place.title.to_lowercase() {
        title if title.starts_with(&begin) => 0,
        title if has(&title) => 1,
        _ => 2,
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_in_a_tab_and_is_found() {
        for (part, title, _) in PLACES {
            assert!(tab_of(part).is_some(), "{part}");
            let found = find(title);
            assert!(found.iter().any(|place| place.title == title), "{title}");
        }
        let hot: Vec<_> = find("  HOT ").into_iter().map(|one| one.title).collect();
        assert_eq!(hot[..2], ["Hotkeys", "A machine is too hot"]);
        assert_eq!(find("volume")[0].part, "sounds");
        assert!(find("zebra").is_empty());
    }
}
