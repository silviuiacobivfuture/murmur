//! Hotkeys. Every desktop has its own way to set them, see [`Place`].

pub mod cosmic;
pub mod gnome;
mod keys;
pub mod native;
mod place;
#[cfg(target_os = "linux")]
pub mod portal;
mod second;

use std::{fmt, str::FromStr};

use serde::{Deserialize, Serialize};

use crate::DesktopError;
pub use place::{Desktop, Place};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    SendClipboard,
    AddFiles,
    History,
    Window,
}

impl Action {
    pub const ALL: [Self; 4] = [
        Self::SendClipboard,
        Self::AddFiles,
        Self::History,
        Self::Window,
    ];

    /// What to run, after the name of the program.
    pub fn arguments(self) -> &'static str {
        match self {
            Self::SendClipboard => "copy --notify",
            Self::AddFiles => "copy --add --notify",
            Self::History => "paste --notify",
            Self::Window => "ui --toggle --notify",
        }
    }

    /// A name for places that need one without spaces.
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::SendClipboard => "murmur-copy",
            Self::AddFiles => "murmur-add",
            Self::History => "murmur-paste",
            Self::Window => "murmur-window",
        }
    }

    /// For the desktop's own list of shortcuts.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::SendClipboard => "murmur: share what you copied",
            Self::AddFiles => "murmur: add files to what you copied",
            Self::History => "murmur: get what you copied last",
            Self::Window => "murmur: open or hide",
        }
    }
}

impl fmt::Display for Action {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::SendClipboard => "send clipboard",
            Self::AddFiles => "add files",
            Self::History => "clipboard history",
            Self::Window => "open window",
        })
    }
}

/// A key by our name for it, such as `C`, `F9` or `PageUp`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key(String);

/// Modifiers and one key. Equal however it was written.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Combo {
    pub(crate) modifiers: Modifiers,
    pub(crate) key: Key,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(crate) struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Windows or Command key.
    pub logo: bool,
}

impl Modifiers {
    /// Adds a modifier by any of its names. Returns false for other words.
    pub(crate) fn add(&mut self, name: &str) -> bool {
        match name.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => self.ctrl = true,
            "alt" | "option" | "mod1" => self.alt = true,
            "shift" => self.shift = true,
            "super" | "win" | "windows" | "cmd" | "command" | "meta" | "mod4" => self.logo = true,
            _ => return false,
        }
        true
    }

    fn names<'a>(self, alt: &'a str, logo: &'a str) -> impl Iterator<Item = &'a str> {
        [
            (self.ctrl, "Ctrl"),
            (self.alt, alt),
            (self.shift, "Shift"),
            (self.logo, logo),
        ]
        .into_iter()
        .filter_map(|(held, name)| held.then_some(name))
    }
}

impl Combo {
    /// As i3 writes it.
    pub(crate) fn for_i3(&self) -> String {
        let key = self.key.keysym();
        let names = self.modifiers.names("Mod1", "Mod4");
        names.chain([key.as_str()]).collect::<Vec<_>>().join("+")
    }

    /// As GNOME writes it.
    pub(crate) fn for_gnome(&self) -> String {
        let names = [
            (self.modifiers.ctrl, "<Control>"),
            (self.modifiers.alt, "<Alt>"),
            (self.modifiers.shift, "<Shift>"),
            (self.modifiers.logo, "<Super>"),
        ];
        let names = names
            .iter()
            .filter_map(|(held, name)| held.then_some(*name));
        names.collect::<String>() + &self.key.keysym()
    }

    /// As COSMIC writes it.
    pub(crate) fn for_cosmic(&self) -> String {
        let names: Vec<_> = self.modifiers.names("Alt", "Super").collect();
        let key = self.key.keysym();
        format!("modifiers: [{}], key: \"{key}\"", names.join(", "))
    }

    /// As the XDG specification for shortcuts writes it.
    #[cfg(any(target_os = "linux", test))]
    pub(crate) fn for_portal(&self) -> String {
        let names = self.modifiers.names("ALT", "LOGO").map(str::to_uppercase);
        names
            .chain([self.key.keysym()])
            .collect::<Vec<_>>()
            .join("+")
    }

    /// As global-hotkey parses it.
    pub(crate) fn for_system(&self) -> String {
        let key = self.key.code();
        let names = self.modifiers.names("Alt", "Super");
        names.chain([key.as_str()]).collect::<Vec<_>>().join("+")
    }
}

impl fmt::Display for Combo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for name in self.modifiers.names("Alt", "Super") {
            write!(f, "{name}+")?;
        }
        f.write_str(&self.key.0)
    }
}

impl FromStr for Combo {
    type Err = DesktopError;

    fn from_str(input: &str) -> Result<Self, DesktopError> {
        let invalid = |why: String| DesktopError::InvalidHotkey {
            input: crate::text::one_line(input, 60),
            why,
        };
        let mut modifiers = Modifiers::default();
        let mut key = None;
        for part in input.split('+').map(str::trim) {
            if part.is_empty() {
                return Err(invalid("a name is missing next to a +".into()));
            }
            if modifiers.add(part) {
                continue;
            }
            let found = Key::parse(part).ok_or_else(|| {
                let part = crate::text::one_line(part, 30);
                invalid(format!("there is no key called {part:?}"))
            })?;
            if key.replace(found).is_some() {
                return Err(invalid("it has more than one key".into()));
            }
        }
        let key = key.ok_or_else(|| invalid("it has only modifiers and no key".into()))?;
        let Modifiers {
            ctrl, alt, logo, ..
        } = modifiers;
        if !(ctrl || alt || logo || key.is_function()) {
            return Err(invalid(
                "it would take over normal typing; add Ctrl, Alt or Super".into(),
            ));
        }
        Ok(Self { modifiers, key })
    }
}

impl TryFrom<String> for Combo {
    type Error = DesktopError;

    fn try_from(value: String) -> Result<Self, DesktopError> {
        value.parse()
    }
}

impl From<Combo> for String {
    fn from(combo: Combo) -> Self {
        combo.to_string()
    }
}

/// The combination for each action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Stored")]
pub struct Hotkeys {
    pub send_clipboard: Combo,
    pub add_files: Combo,
    pub history: Combo,
    pub window: Combo,
    /// More combinations beside these, see `with_second`. Versions that do not
    /// know them leave them out.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<(Action, Combo)>,
}

/// As kept in the settings, also by versions that knew only three.
#[derive(Deserialize)]
struct Stored {
    send_clipboard: Combo,
    #[serde(default)]
    add_files: Option<Combo>,
    history: Combo,
    window: Combo,
    #[serde(default)]
    also: Vec<(Action, Combo)>,
}

impl From<Stored> for Hotkeys {
    fn from(stored: Stored) -> Self {
        // With the modifiers that the Human chose for the others.
        let add = || Combo {
            modifiers: stored.send_clipboard.modifiers,
            key: Key("Equal".into()),
        };
        Self {
            add_files: stored.add_files.unwrap_or_else(add),
            send_clipboard: stored.send_clipboard,
            history: stored.history,
            window: stored.window,
            also: stored.also,
        }
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        let combo = |key: &str| Combo {
            modifiers: Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                logo: false,
            },
            key: Key(key.into()),
        };
        Self {
            send_clipboard: combo("C"),
            add_files: combo("Equal"),
            history: combo("V"),
            window: combo("M"),
            also: Vec::new(),
        }
    }
}

impl Hotkeys {
    pub fn get(&self, action: Action) -> &Combo {
        match action {
            Action::SendClipboard => &self.send_clipboard,
            Action::AddFiles => &self.add_files,
            Action::History => &self.history,
            Action::Window => &self.window,
        }
    }

    pub fn set(&mut self, action: Action, combo: Combo) {
        match action {
            Action::SendClipboard => self.send_clipboard = combo,
            Action::AddFiles => self.add_files = combo,
            Action::History => self.history = combo,
            Action::Window => self.window = combo,
        }
    }

    /// Checks that no combination is used twice.
    pub fn validate(&self) -> Result<(), DesktopError> {
        for (at, (_, combo)) in self.all().enumerate() {
            let mut earlier = self.all().take(at);
            if let Some((other, _)) = earlier.find(|(_, other)| *other == combo) {
                return Err(DesktopError::HotkeyTaken {
                    combo: combo.to_string(),
                    by: format!("murmur's own {other} hotkey"),
                });
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Combo {
        text.parse().unwrap()
    }

    #[test]
    fn spelling_and_order_do_not_matter() {
        let expected = parse("Ctrl+Alt+Shift+C");
        for same in ["shift+mod1+CONTROL+c", " Option + Shift+ctrl +C"] {
            assert_eq!(parse(same), expected);
        }
        assert_eq!(expected.to_string(), "Ctrl+Alt+Shift+C");
        assert_eq!(expected.for_i3(), "Ctrl+Mod1+Shift+c");
        assert_eq!(expected.for_gnome(), "<Control><Alt><Shift>c");
        assert_eq!(expected.for_portal(), "CTRL+ALT+SHIFT+c");
        assert_eq!(parse("Super+plus").for_portal(), "LOGO+equal");
        let cosmic = r#"modifiers: [Alt, Super], key: "Prior""#;
        assert_eq!(parse("Super+Alt+PageUp").for_cosmic(), cosmic);
        assert_eq!(parse("win+Prior").to_string(), "Super+PageUp");
        assert_eq!(Hotkeys::default().send_clipboard, expected);
    }

    #[test]
    fn mistakes_are_explained() {
        for (input, why) in [
            ("", "missing"),
            ("Ctrl+", "missing"),
            ("Ctrl+Alt", "no key"),
            ("Ctrl+A+B", "more than one"),
            ("Ctrl+Banana", "Banana"),
            ("Shift+a", "typing"),
            ("a", "typing"),
            ("F25", "no key called"),
        ] {
            let error = input.parse::<Combo>().unwrap_err();
            let DesktopError::InvalidHotkey { why: actual, .. } = &error else {
                panic!("{error:?}");
            };
            assert!(actual.contains(why), "{input:?} gave {actual:?}");
        }
        assert_eq!(parse("F9").to_string(), "F9");
    }

    #[test]
    fn one_combination_cannot_do_two_things() {
        let mut keys = Hotkeys::default();
        assert!(keys.validate().is_ok());
        keys.set(Action::Window, parse("control+shift+alt+v"));
        assert!(matches!(
            keys.validate(),
            Err(DesktopError::HotkeyTaken { .. })
        ));
    }

    #[test]
    fn settings_round_trip() {
        let json = serde_json::to_string(&Hotkeys::default()).unwrap();
        assert!(json.contains("\"Ctrl+Alt+Shift+C\""));
        assert_eq!(
            serde_json::from_str::<Hotkeys>(&json).unwrap(),
            Hotkeys::default()
        );
        // Written before files could be added.
        let old = r#"{"send_clipboard":"Super+Shift+C","history":"F8","window":"F9"}"#;
        let old: Hotkeys = serde_json::from_str(old).unwrap();
        assert_eq!(old.add_files, parse("Super+Shift+Equal"));
    }
}
