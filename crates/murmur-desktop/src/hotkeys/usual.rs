//! The keys that murmur sets up by itself, and those of older versions.

use super::{Action, Combo, Hotkeys, Key, Modifiers};

/// Moonlight takes the first ones during a stream, and has its own action for its V.
const OLD: [Modifiers; 2] = [
    Modifiers {
        ctrl: true,
        alt: true,
        shift: true,
        logo: false,
    },
    Modifiers {
        ctrl: false,
        alt: true,
        shift: true,
        logo: true,
    },
];

fn with(modifiers: Modifiers) -> Hotkeys {
    let combo = |key: &str| Combo {
        modifiers,
        key: Key(key.into()),
    };
    Hotkeys {
        send_clipboard: combo("C"),
        add_files: combo("Equal"),
        history: combo("V"),
        window: combo("M"),
    }
}

impl Default for Hotkeys {
    fn default() -> Self {
        with(Modifiers {
            ctrl: true,
            alt: true,
            shift: false,
            logo: true,
        })
    }
}

impl Hotkeys {
    /// Whether these are keys that an older version chose. Any other set is a choice of the
    /// Human.
    pub fn are_old(&self) -> bool {
        OLD.iter().any(|old| *self == with(*old))
    }

    /// Every action with its combination.
    pub fn all(&self) -> impl Iterator<Item = (Action, &Combo)> {
        Action::ALL.into_iter().map(|it| (it, self.get(it)))
    }

    /// One of them that Moonlight keeps for itself.
    pub fn taken_by_moonlight(&self) -> Option<&Combo> {
        let mut all = self.all().map(|(_, combo)| combo);
        all.find(|combo| combo.is_of_moonlight())
    }
}

impl Combo {
    /// Moonlight's own shortcuts are Ctrl+Alt+Shift and one of these letters.
    pub(crate) fn is_of_moonlight(&self) -> bool {
        self.modifiers == OLD[0] && "QZXSMVDCLE".contains(&self.key.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_whole_sets_of_murmur_are_old() {
        let usual = Hotkeys::default();
        let all: Vec<_> = usual.all().map(|(_, combo)| combo.to_string()).collect();
        let expected = ["C", "Equal", "V", "M"].map(|key| format!("Ctrl+Alt+Super+{key}"));
        assert_eq!(all, expected);
        assert!(!usual.are_old() && usual.taken_by_moonlight().is_none());
        for old in OLD {
            let mut set = with(old);
            assert!(set.are_old());
            set.set(Action::Window, "F9".parse().unwrap());
            assert!(!set.are_old());
        }
        let taken = with(OLD[0]);
        let taken = taken.taken_by_moonlight().map(Combo::to_string);
        assert_eq!(taken.as_deref(), Some("Ctrl+Alt+Shift+C"));
        assert!(with(OLD[1]).taken_by_moonlight().is_none());
    }

    #[test]
    fn what_a_version_with_two_sets_stored_is_old() {
        let text = r#"{"send_clipboard":"Alt+Shift+Super+C","add_files":"Alt+Shift+Super+Equal",
            "history":"Alt+Shift+Super+V","window":"Alt+Shift+Super+M",
            "also":[["history","Ctrl+Alt+Shift+V"]]}"#;
        let stored: Hotkeys = serde_json::from_str(text).unwrap();
        assert!(stored.are_old());
        assert!(!serde_json::to_string(&stored).unwrap().contains("also"));
    }
}
