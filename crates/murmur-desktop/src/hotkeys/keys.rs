//! Key names: ours, i3's keysym, the W3C code that global-hotkey uses, and the
//! X11 keycode of that key on a US keyboard, for `bindcode` lines.

use super::Key;

#[rustfmt::skip]
const NAMED: [(&str, &str, &str, u8); 29] = [
    ("Space", "space", "Space", 65),
    ("Enter", "Return", "Enter", 36),
    ("Tab", "Tab", "Tab", 23),
    ("Escape", "Escape", "Escape", 9),
    ("Backspace", "BackSpace", "Backspace", 22),
    ("Delete", "Delete", "Delete", 119),
    ("Insert", "Insert", "Insert", 118),
    ("Home", "Home", "Home", 110),
    ("End", "End", "End", 115),
    ("PageUp", "Prior", "PageUp", 112),
    ("PageDown", "Next", "PageDown", 117),
    ("Left", "Left", "ArrowLeft", 113),
    ("Right", "Right", "ArrowRight", 114),
    ("Up", "Up", "ArrowUp", 111),
    ("Down", "Down", "ArrowDown", 116),
    ("Print", "Print", "PrintScreen", 107),
    ("Pause", "Pause", "Pause", 127),
    ("Minus", "minus", "Minus", 20),
    ("Equal", "equal", "Equal", 21),
    ("BracketLeft", "bracketleft", "BracketLeft", 34),
    ("BracketRight", "bracketright", "BracketRight", 35),
    ("Semicolon", "semicolon", "Semicolon", 47),
    ("Quote", "apostrophe", "Quote", 48),
    ("Backquote", "grave", "Backquote", 49),
    ("Backslash", "backslash", "Backslash", 51),
    ("Comma", "comma", "Comma", 59),
    ("Period", "period", "Period", 60),
    ("Slash", "slash", "Slash", 61),
    ("Menu", "Menu", "ContextMenu", 135),
];

/// Other names for the same keys.
const ALIASES: [(&str, &str); 24] = [
    // On the same key as =. A + itself separates names.
    ("plus", "Equal"),
    ("esc", "Escape"),
    ("del", "Delete"),
    ("ins", "Insert"),
    ("return", "Enter"),
    ("page_up", "PageUp"),
    ("page_down", "PageDown"),
    ("arrowleft", "Left"),
    ("arrowright", "Right"),
    ("arrowup", "Up"),
    ("arrowdown", "Down"),
    ("printscreen", "Print"),
    ("-", "Minus"),
    ("=", "Equal"),
    ("[", "BracketLeft"),
    ("]", "BracketRight"),
    (";", "Semicolon"),
    ("'", "Quote"),
    ("`", "Backquote"),
    ("\\", "Backslash"),
    (",", "Comma"),
    (".", "Period"),
    ("/", "Slash"),
    ("contextmenu", "Menu"),
];

/// Letters and digits by keycode, one keyboard row each.
const ROWS: [(u8, &str); 4] = [
    (10, "1234567890"),
    (24, "QWERTYUIOP"),
    (38, "ASDFGHJKL"),
    (52, "ZXCVBNM"),
];

impl Key {
    /// Accepts our names, i3's and common others, in any case.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        let mut letters = name.chars();
        if let (Some(c), None) = (letters.next(), letters.next())
            && c.is_ascii_alphanumeric()
        {
            return Some(Self(c.to_ascii_uppercase().to_string()));
        }
        if let Some(number) = name.strip_prefix(['F', 'f'])
            && let Ok(number @ 1..=24) = number.parse::<u8>()
        {
            return Some(Self(format!("F{number}")));
        }
        let same = |other: &str| other.eq_ignore_ascii_case(name);
        let alias = ALIASES
            .iter()
            .find(|(alias, _)| same(alias))
            .map(|(_, key)| *key);
        NAMED
            .iter()
            .find(|(ours, keysym, code, _)| {
                same(ours) || same(keysym) || same(code) || alias == Some(ours)
            })
            .map(|(ours, ..)| Self((*ours).to_owned()))
    }

    pub(crate) fn from_keycode(keycode: u8) -> Option<Self> {
        for (first, row) in ROWS {
            let at = keycode.checked_sub(first).map(usize::from);
            if let Some(c) = at.and_then(|at| row.chars().nth(at)) {
                return Some(Self(c.to_string()));
            }
        }
        match keycode {
            67..=76 => Some(Self(format!("F{}", keycode - 66))),
            95 | 96 => Some(Self(format!("F{}", keycode - 84))),
            _ => NAMED
                .iter()
                .find(|(.., code)| *code == keycode)
                .map(|(ours, ..)| Self((*ours).to_owned())),
        }
    }

    fn named(&self) -> Option<&'static (&'static str, &'static str, &'static str, u8)> {
        NAMED.iter().find(|(ours, ..)| *ours == self.0)
    }

    pub(crate) fn keysym(&self) -> String {
        match self.named() {
            Some((_, keysym, ..)) => (*keysym).to_owned(),
            None if self.0.len() == 1 => self.0.to_ascii_lowercase(),
            None => self.0.clone(),
        }
    }

    /// The name global-hotkey parses.
    pub(crate) fn code(&self) -> String {
        match self.named() {
            Some((_, _, code, _)) => (*code).to_owned(),
            None if self.0.len() > 1 => self.0.clone(),
            None if self.0.as_bytes().first().is_some_and(u8::is_ascii_digit) => {
                format!("Digit{}", self.0)
            }
            None => format!("Key{}", self.0),
        }
    }

    pub(crate) fn is_function(&self) -> bool {
        self.0.len() > 1 && self.named().is_none()
    }
}
