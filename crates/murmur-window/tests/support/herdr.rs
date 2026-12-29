//! The layout herdr with two rooms, for tests and pictures.

use eframe::egui::{Key, Modifiers};
use egui_kittest::{
    HarnessBuilder,
    kittest::{By, Queryable},
};

use super::{Fake, State, people, stage::Stage, work};

pub const LARGE: (f32, f32) = (1280.0, 800.0);
pub const PHONE: (f32, f32) = (390.0, 844.0);

pub fn state() -> State {
    let mut state = people::shared();
    state.work = work::sample();
    state
}

/// Opens the window as somebody who chose this layout before.
pub fn open(
    state: Option<State>,
    size: (f32, f32),
    look: &str,
    adjust: impl FnOnce(
        HarnessBuilder<Option<murmur_window::App>>,
    ) -> HarnessBuilder<Option<murmur_window::App>>,
) -> Stage {
    let mut stage = Stage::build(None, size, adjust);
    stage.close();
    let path = stage.folder.path().join("window.json");
    let prefs = format!(r#"{{"layout":"herdr","theme":"{look}"}}"#);
    std::fs::write(path, prefs).unwrap();
    stage.daemon = state.map(|state| Fake::start(stage.socket(), state));
    for _ in 0..3 {
        stage.settle();
    }
    stage
}

pub fn opened(state: State) -> Stage {
    open(Some(state), LARGE, "dark", |builder| builder)
}

/// With five more agents on the desk, and nothing that waits there.
pub fn many() -> State {
    let mut state = state();
    let machine = &mut state.status.machines[0];
    let model = machine.agents[0].clone();
    for name in ["one", "two", "three", "four", "five"] {
        let mut agent = model.clone();
        (agent.name, agent.title) = (name.parse().unwrap(), name.into());
        machine.agents.push(agent);
    }
    state.status.approvals.clear();
    state
}

impl Stage {
    /// Shows these agents as well, beside each other.
    pub fn add_panes(&mut self, names: &[&str]) {
        for name in names {
            self.after(Key::V);
            self.press_line(&format!("{name}, "));
        }
    }

    /// Ctrl+B and then a key.
    pub fn after(&mut self, key: Key) {
        self.after_with(Modifiers::NONE, key);
    }

    pub fn after_with(&mut self, modifiers: Modifiers, key: Key) {
        self.press(Modifiers::CTRL, Key::B);
        // A keyboard tells of Shift itself too.
        if modifiers.shift {
            self.window.key_press_modifiers(modifiers, Key::ShiftLeft);
        }
        self.press(modifiers, key);
    }

    pub fn press_at(&mut self, at: eframe::egui::Pos2) {
        self.window.drag_at(at);
        self.window.step();
        self.window.drop_at(at);
        self.settle();
    }

    /// The names of the visible panes, without their machines. The one with the
    /// focus says so.
    pub fn panes(&self) -> Vec<String> {
        let short = |name: String| {
            let (title, focus) = match name.strip_suffix(", has the focus") {
                Some(title) => (title, ", has the focus"),
                None => (name.as_str(), ""),
            };
            let title = title.rsplit_once(" on ").map_or(title, |(title, _)| title);
            format!("{title}{focus}")
        };
        self.names("Pane: ").into_iter().map(short).collect()
    }

    /// How often a text can be seen.
    pub fn count(&self, text: &str) -> usize {
        self.window.query_all_by_label_contains(text).count()
    }

    /// The names that begin like this, without that beginning.
    pub fn names(&self, start: &str) -> Vec<String> {
        let all =
            By::new().predicate(|node| node.label().is_some_and(|label| label.starts_with(start)));
        let names = self.window.query_all(all);
        names
            .filter_map(|node| {
                use egui_kittest::kittest::NodeT;
                let label = node.accesskit_node().label()?;
                Some(label.strip_prefix(start)?.to_owned())
            })
            .collect()
    }
}
