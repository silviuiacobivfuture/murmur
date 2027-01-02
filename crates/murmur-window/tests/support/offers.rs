//! More that a stage can find and choose.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{By, NodeT, Queryable};

use super::stage::Stage;

impl Stage {
    /// Whether something is explained with this.
    pub fn describes(&self, text: &str) -> bool {
        let told = By::new().predicate(|node| {
            let about = node.description();
            about.is_some_and(|about| about.contains(text))
        });
        self.window.query_all(told).next().is_some()
    }

    /// Chooses one of the answers on offer, whose name begins like this.
    pub fn tick(&mut self, name: &str) {
        let offer = By::new().predicate(|node| {
            let is_offer = matches!(node.role(), Role::RadioButton | Role::CheckBox);
            is_offer && node.label().is_some_and(|label| label.starts_with(name))
        });
        self.window.get(offer).click();
        self.settle();
    }
}
