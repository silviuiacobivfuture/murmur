//! Which states a task goes through with the checks of its project, and which it skips.

use crate::{Check, FlowRules, Stage};

impl FlowRules {
    /// The states of a task without risk, in order. Empty where agents work free.
    pub fn states(&self) -> Vec<Stage> {
        if self.is_off() {
            return Vec::new();
        }
        let all = [
            Stage::ToDo,
            Stage::InWork,
            Stage::Review,
            Stage::You,
            Stage::Done,
        ];
        let skipped = self.skipped();
        let stays = all.into_iter().filter(|stage| !skipped.contains(stage));
        stays.collect()
    }

    pub fn skipped(&self) -> Vec<Stage> {
        let all = [
            (Check::Review, Stage::Review),
            (Check::YouFinish, Stage::You),
        ];
        let off = all
            .into_iter()
            .filter(|(check, _)| !self.is_off() && !self.has(*check));
        off.map(|(_, stage)| stage).collect()
    }

    /// Such as "To do → In work → Done".
    pub fn way(&self) -> String {
        let words: Vec<_> = self.states().into_iter().map(Stage::word).collect();
        words.join(" → ")
    }

    /// For the Human: the way, and what is skipped.
    pub fn way_words(&self) -> String {
        if self.is_off() {
            return "murmur moves no task here.".into();
        }
        let skipped: Vec<_> = self.skipped().into_iter().map(Stage::word).collect();
        let risky = match self.has(Check::Careful) && !self.has(Check::YouFinish) {
            true => " You still finish risky tasks and goals.",
            false => "",
        };
        match skipped.is_empty() {
            true => format!("{}. No state is skipped.", self.way()),
            false => format!("{}. Skipped: {}.{risky}", self.way(), skipped.join(", ")),
        }
    }

    /// For an agent: the way, and what it must not spend time on.
    pub fn way_for_agents(&self) -> Option<String> {
        if self.is_off() {
            return None;
        }
        let mut words = format!("A task goes here: {}.", self.way());
        if !self.has(Check::Review) {
            words += " Review is skipped, so wait for no reviewer and ask for none.";
        }
        let off = Check::ALL.into_iter().filter(|check| {
            let is_state = matches!(check, Check::Review | Check::YouFinish);
            // Without a review nobody proves anything.
            let is_part = *check == Check::Proof && !self.has(Check::Review);
            !self.has(*check) && !is_state && !is_part && *check != Check::Reminders
        });
        let off: Vec<_> = off.map(Check::word).collect();
        if !off.is_empty() {
            words += &format!(" Turned off, so spend no time on it: {}.", off.join("; "));
        }
        Some(words)
    }
}

#[cfg(test)]
mod tests {
    use crate::{Check, Finisher, FlowRules, Level, Preset};

    fn rules(level: &Level) -> FlowRules {
        FlowRules::new(level, Finisher::Reviewer, false)
    }

    #[test]
    fn the_level_decides_which_states_are_skipped() {
        let of = |preset| rules(&Level::of(preset));
        assert_eq!(
            of(Preset::Strict).way(),
            "To do → In work → Review → You finish it → Done"
        );
        assert_eq!(of(Preset::Normal).way(), "To do → In work → Review → Done");
        assert!(of(Preset::Strict).skipped().is_empty());
        let alone = rules(&Level::of(Preset::Light).with(Check::Review, false));
        assert_eq!(alone.way(), "To do → In work → Done");
        assert!(
            alone
                .way_words()
                .contains("Skipped: Review, You finish it.")
        );
        assert!(of(Preset::Off).states().is_empty());
    }

    #[test]
    fn an_agent_hears_what_it_does_not_have_to_do() {
        let light = rules(&Level::of(Preset::Light))
            .way_for_agents()
            .unwrap_or_default();
        assert!(
            light.contains("Proof for each point; Program check"),
            "{light}"
        );
        let alone = rules(&Level::of(Preset::Light).with(Check::Review, false));
        let alone = alone.way_for_agents().unwrap_or_default();
        assert!(
            alone.contains("Review is skipped") && !alone.contains("Proof"),
            "{alone}"
        );
        assert_eq!(rules(&Level::of(Preset::Off)).way_for_agents(), None);
        let strict = rules(&Level::of(Preset::Strict))
            .way_for_agents()
            .unwrap_or_default();
        assert!(!strict.contains("Turned off"), "{strict}");
    }
}
