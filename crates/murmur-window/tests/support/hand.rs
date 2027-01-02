//! What a person does with the pointer in the window.

use eframe::egui::{Modifiers, accesskit::Role, vec2};
use egui_kittest::kittest::{By, NodeT, Queryable};

use super::stage::Stage;

impl Stage {
    /// Opens or closes a line whose name begins like this.
    pub fn press_line(&mut self, name: &str) {
        let of = |role: Role| {
            let line = By::new().predicate(move |node| {
                node.role() == role && node.label().is_some_and(|label| label.starts_with(name))
            });
            self.window.query_all(line).next()
        };
        let line = of(Role::Button).or_else(|| of(Role::ListItem));
        line.expect(name).click();
        self.settle();
    }

    /// Turns the wheel over the middle of the window. Down is positive.
    pub fn scroll(&mut self, by: f32) {
        self.turn_wheel(by);
        self.settle();
        self.settle();
    }

    pub fn turn_wheel(&mut self, by: f32) {
        let middle = self.window.ctx.content_rect().center();
        self.window.hover_at(middle);
        self.window.event(eframe::egui::Event::MouseWheel {
            unit: eframe::egui::MouseWheelUnit::Point,
            delta: vec2(0.0, -by),
            phase: eframe::egui::TouchPhase::Move,
            source: eframe::egui::MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        });
    }

    /// Clicks the first widget whose name has this in it.
    pub fn click_on(&mut self, part: &str) {
        let mut all = self.window.get_all_by_label_contains(part);
        all.next().unwrap().click();
        drop(all);
        self.settle();
    }

    /// Brings the first widget whose name begins like this into view, and clicks it once it
    /// stands still: answers that arrive can move what is below them.
    pub fn reach(&mut self, name: &str) {
        let mut before = None;
        for _ in 0..40 {
            let widget = By::new().predicate(|node| {
                let is_named = node.label().is_some_and(|label| label.starts_with(name));
                is_named && node.role() != Role::Label
            });
            let mut found = self.window.query_all(widget);
            let Some(first) = found.next() else {
                drop(found);
                panic!("{name:?} is not there, only {:?}", self.names(""));
            };
            let place = Some(first.rect());
            let is_still = place == before;
            match is_still {
                true => first.click(),
                false => first.scroll_to_me(),
            }
            drop(found);
            self.settle();
            if is_still {
                return;
            }
            before = place;
        }
        panic!("{name:?} never stood still");
    }

    /// Chooses in the first menu whose name begins like this.
    pub fn pick(&mut self, menu: &str, option: &str) {
        self.pick_in_menu(menu, Role::MenuItemRadio, option);
    }

    /// Opens a menu of actions and does one of them. In a low window it is scrolled first.
    pub fn act(&mut self, menu: &str, action: &str) {
        self.pick_in_menu(menu, Role::MenuItem, action);
    }

    fn pick_in_menu(&mut self, menu: &str, role: Role, name: &str) {
        self.reach(menu);
        self.window.get_by_role_and_label(role, name).scroll_to_me();
        self.settle();
        self.window.get_by_role_and_label(role, name).click();
        self.settle();
    }

    /// Clicks the first widget with exactly this name: a field, and not the words above it.
    pub fn click(&mut self, label: &str) {
        let mut all: Vec<_> = self.window.get_all_by_label(label).collect();
        all.sort_by_key(|node| node.accesskit_node().role() == Role::Label);
        all[0].click();
        drop(all);
        self.settle();
    }
}
