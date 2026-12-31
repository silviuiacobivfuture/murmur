//! A second set of keys beside the Human's own.
//!
//! Older versions told people with Moonlight to use Super+Alt+Shift, since
//! Moonlight takes Ctrl+Alt+Shift during a stream. The guide and the screens
//! name Ctrl+Alt+Shift, so there both sets work.

use super::{Action, Combo, Hotkeys, Key, Modifiers};

impl Hotkeys {
    /// Super+Alt+Shift with the usual letters.
    pub fn beside_moonlight() -> Self {
        let combo = |key: &str| Combo {
            modifiers: Modifiers {
                ctrl: false,
                alt: true,
                shift: true,
                logo: true,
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

    /// Only the Human's own set.
    pub fn own(&self) -> Self {
        Self {
            also: Vec::new(),
            ..self.clone()
        }
    }

    /// With the usual keys as well, except those that something else uses. Only
    /// for the one set that murmur itself suggested.
    pub fn with_usual(&self, is_taken: impl Fn(Action) -> bool) -> Self {
        let mut hotkeys = self.own();
        if hotkeys == Self::beside_moonlight() {
            let usual = Self::default();
            let free = Action::ALL.into_iter().filter(|action| !is_taken(*action));
            hotkeys.also = free.map(|it| (it, usual.get(it).clone())).collect();
        }
        hotkeys
    }

    /// Every combination: the Human's own first, then the second set.
    pub fn all(&self) -> impl Iterator<Item = (Action, &Combo)> {
        let own = Action::ALL.into_iter().map(|it| (it, self.get(it)));
        own.chain(self.also.iter().map(|(action, combo)| (*action, combo)))
    }

    /// The combinations of one action.
    pub fn of(&self, action: Action) -> impl Iterator<Item = &Combo> {
        self.all()
            .filter_map(move |(other, combo)| (other == action).then_some(combo))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_set_that_murmur_suggested_gets_a_second_one() {
        let set = Hotkeys::beside_moonlight();
        assert_eq!(set.send_clipboard.to_string(), "Alt+Shift+Super+C");
        let both = set.with_usual(|action| action == Action::Window);
        assert_eq!(both.own(), set);
        assert_eq!(both.all().count(), 7);
        assert_eq!(both.of(Action::Window).count(), 1);
        assert!(both.validate().is_ok());
        // Done again, it stays the same.
        assert_eq!(both.with_usual(|action| action == Action::Window), both);

        let mut other = set.clone();
        other.set(Action::Window, "F9".parse().unwrap());
        for chosen in [other, Hotkeys::default()] {
            assert_eq!(chosen.with_usual(|_| false), chosen);
        }
    }

    #[test]
    fn older_versions_can_read_what_is_stored() {
        let own = Hotkeys::beside_moonlight();
        let text = serde_json::to_string(&own).unwrap();
        assert!(!text.contains("also"), "{text}");
        let both = own.with_usual(|_| false);
        let json = serde_json::to_value(&both).unwrap();
        // The four that every version knows are where they always were.
        assert_eq!(json["window"], "Alt+Shift+Super+M");
        assert_eq!(serde_json::from_value::<Hotkeys>(json).unwrap(), both);
    }
}
