//! The settings, which have tabs.

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::stage::Stage;

impl Stage {
    /// Opens a tab of the settings.
    pub fn setting(&mut self, tab: &str) {
        self.view("Settings");
        // On a phone, the last ones are beside the edge.
        self.window
            .get_by_role_and_label(Role::Tab, tab)
            .scroll_to_me();
        self.settle();
        self.window.get_by_role_and_label(Role::Tab, tab).click();
        self.settle();
    }

    /// Shows Plane, which the settings lead to.
    pub fn open_plane(&mut self) {
        self.setting("Tasks");
        let word = match self.shows("Connect Plane") {
            true => "Connect Plane",
            false => "Plane",
        };
        self.window
            .get_by_role_and_label(Role::Button, word)
            .scroll_to_me();
        self.settle();
        self.window
            .get_by_role_and_label(Role::Button, word)
            .click();
        self.settle();
    }
}
