//! A second set of keys beside the Human's own.
//!
//! The guide and the screens name Ctrl+Alt+Shift, which Moonlight takes during a
//! stream. Only Super+Alt+Shift can reach the computer at the other end, and that
//! one does not know that it is streamed. So both sets work wherever they can.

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

    /// The set that belongs beside this one. Only murmur's own two have one: any other
    /// is a choice of the Human.
    pub fn second(&self) -> Option<Self> {
        let (usual, beside) = (Self::default(), Self::beside_moonlight());
        match self.own() {
            own if own == usual => Some(beside),
            own if own == beside => Some(usual),
            _ => None,
        }
    }

    /// With the second set as well, except those that something else uses.
    pub fn with_second(&self, is_taken: impl Fn(Action, &Combo) -> bool) -> Self {
        let mut hotkeys = self.own();
        if let Some(second) = self.second() {
            let all = Action::ALL.into_iter().map(|it| (it, second.get(it)));
            let free = all.filter(|(action, combo)| !is_taken(*action, combo));
            hotkeys.also = free
                .map(|(action, combo)| (action, combo.clone()))
                .collect();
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
    fn only_the_two_sets_of_murmur_belong_together() {
        let set = Hotkeys::beside_moonlight();
        assert_eq!(set.send_clipboard.to_string(), "Alt+Shift+Super+C");
        let both = set.with_second(|action, _| action == Action::Window);
        assert_eq!(both.own(), set);
        assert_eq!(both.all().count(), 7);
        assert_eq!(both.of(Action::Window).count(), 1);
        assert!(both.validate().is_ok());
        // Done again, it stays the same.
        assert_eq!(both.with_second(|action, _| action == Action::Window), both);
        // At the other end of a stream, nothing tells of Moonlight.
        let usual = Hotkeys::default().with_second(|_, _| false);
        assert_eq!(usual.own(), Hotkeys::default());
        let pasting: Vec<_> = usual.of(Action::History).map(Combo::to_string).collect();
        assert_eq!(pasting, ["Ctrl+Alt+Shift+V", "Alt+Shift+Super+V"]);

        let mut other = set.clone();
        other.set(Action::Window, "F9".parse().unwrap());
        assert_eq!(other.with_second(|_, _| false), other);
    }

    #[test]
    fn older_versions_can_read_what_is_stored() {
        let own = Hotkeys::beside_moonlight();
        let text = serde_json::to_string(&own).unwrap();
        assert!(!text.contains("also"), "{text}");
        let both = own.with_second(|_, _| false);
        let json = serde_json::to_value(&both).unwrap();
        // The four that every version knows are where they always were.
        assert_eq!(json["window"], "Alt+Shift+Super+M");
        assert_eq!(serde_json::from_value::<Hotkeys>(json).unwrap(), both);
    }
}
