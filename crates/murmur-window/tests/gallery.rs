//! The controls that several screens share: what they do by mouse and by keys,
//! and what a screen reader says. `src/gallery.rs` fills them.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use eframe::egui::{
    Event, Key, Modifiers, UiBuilder, Vec2,
    accesskit::{AriaCurrent, Invalid, Role, Toggled},
};
use egui_kittest::{
    Harness,
    kittest::{By, NodeT, Queryable},
};
use murmur_window::gallery::Gallery;

const WIDE: (f32, f32) = (1280.0, 800.0);
const PHONE: (f32, f32) = (390.0, 844.0);

struct Stage(Harness<'static, Option<Gallery>>);

impl Stage {
    fn new(size: (f32, f32)) -> Self {
        let builder = Harness::builder().with_size(Vec2::from(size));
        let window = builder.build_ui_state(
            |ui, gallery: &mut Option<Gallery>| {
                let gallery = gallery.get_or_insert_with(|| Gallery::new(ui.ctx()));
                let place = ui.ctx().content_rect().shrink(12.0);
                gallery.ui(&mut ui.new_child(UiBuilder::new().max_rect(place)));
            },
            None,
        );
        let mut stage = Self(window);
        stage.settle();
        stage
    }

    /// A jump scrolls for a moment.
    fn settle(&mut self) {
        for _ in 0..40 {
            self.0.step();
        }
    }

    fn gallery(&mut self) -> &mut Gallery {
        self.0.state_mut().as_mut().unwrap()
    }

    fn said(&mut self) -> String {
        std::mem::take(&mut self.gallery().said).join()
    }

    fn press(&mut self, role: Role, name: &str) {
        // As a screen reader does it, also where one would have to scroll first.
        self.0.get_by_role_and_label(role, name).click_accesskit();
        self.settle();
    }

    fn button(&mut self, name: &str) {
        self.press(Role::Button, name);
    }

    fn key(&mut self, modifiers: Modifiers, key: Key) {
        self.0.key_press_modifiers(modifiers, key);
        self.settle();
    }

    fn enter(&mut self) {
        self.key(Modifiers::NONE, Key::Enter);
    }

    fn write(&mut self, text: &str) {
        self.0.event(Event::Text(text.into()));
        self.settle();
    }

    /// The name of what the keyboard acts on.
    fn focused(&self) -> String {
        let focused = By::new().predicate(|node| node.is_focused());
        let found = self.0.query_all(focused).next();
        found
            .and_then(|node| node.accesskit_node().label())
            .unwrap_or_default()
    }

    fn shows(&self, text: &str) -> bool {
        self.0.query_all_by_label_contains(text).next().is_some()
    }
}

trait Join {
    fn join(self) -> String;
}

impl Join for Vec<String> {
    fn join(self) -> String {
        self[..].join(",")
    }
}

#[test]
fn a_jump_leads_to_its_part_and_takes_the_keyboard_along() {
    for size in [WIDE, PHONE] {
        let mut stage = Stage::new(size);
        let chosen = |stage: &Stage| {
            let marked = By::new().predicate(|node| {
                node.role() == Role::ListItem && node.toggled() == Some(Toggled::True)
            });
            stage.0.get(marked).accesskit_node().label().unwrap()
        };
        assert_eq!(chosen(&stage), "About");
        // The last one is too short to reach the top, and is marked all the same.
        for part in ["Name", "Versions", "Tasks", "About"] {
            stage.press(Role::ListItem, part);
            assert_eq!(chosen(&stage), part, "{size:?}");
            assert_eq!(stage.focused(), part, "{size:?}");
            let title = stage.0.get_by_role_and_label(Role::Heading, part).rect();
            let window = stage.0.ctx.content_rect();
            assert!(window.contains_rect(title), "{part} {title:?} {size:?}");
        }
        stage.press(Role::ListItem, "Name");
        stage.key(Modifiers::NONE, Key::Tab);
        assert_eq!(stage.focused(), "Name of the agent");
    }
}

#[test]
fn a_value_is_changed_where_it_is() {
    for size in [WIDE, PHONE] {
        let mut stage = Stage::new(size);
        stage.button("Edit Done means");
        assert_eq!(stage.focused(), "Done means");
        stage.write("Orders arrive.");
        stage.key(Modifiers::NONE, Key::Escape);
        assert_eq!(stage.gallery().done, "", "Escape changes nothing");
        assert_eq!(stage.focused(), "Edit Done means");
        stage.enter();
        stage.write(" Orders arrive. ");
        stage.enter();
        assert_eq!(stage.gallery().done, "Orders arrive.");
        assert_eq!(stage.focused(), "Edit Done means");
        // With several lines, Enter begins the next one.
        stage.button("Edit Rules");
        assert_eq!(stage.focused(), "Rules");
        stage.key(Modifiers::COMMAND, Key::End);
        stage.enter();
        stage.write("- Ask first.");
        stage.key(Modifiers::COMMAND, Key::Enter);
        assert!(stage.gallery().rules.ends_with("release.\n- Ask first."));
        stage.button("Put back: Rules");
        assert_eq!(stage.said(), "back");
    }
}

#[test]
fn a_field_says_what_is_wrong_and_what_would_be_right() {
    let mut stage = Stage::new(WIDE);
    let field = |stage: &Stage| {
        let node = stage
            .0
            .get_by_role_and_label(Role::TextInput, "Name of the agent");
        let node = node.accesskit_node();
        (
            node.data().invalid(),
            node.data().description().unwrap_or_default().to_owned(),
        )
    };
    let (invalid, about) = field(&stage);
    assert_eq!(invalid, Some(Invalid::True));
    assert!(
        about.contains("\"lead\" has a meaning already. It always means"),
        "{about}"
    );
    stage.button("Use api");
    assert_eq!(stage.gallery().name, "api");
    assert_eq!(stage.focused(), "Name of the agent");
    assert_eq!(field(&stage).0, None);
    assert!(stage.shows("It becomes its address"));
    stage.key(Modifiers::COMMAND, Key::A);
    stage.write("My Name");
    assert_eq!(stage.gallery().name, "My Name", "what was typed stays");
    assert!(stage.shows("Use my-name"));
    // Nothing typed is not a mistake yet.
    stage.key(Modifiers::COMMAND, Key::A);
    stage.key(Modifiers::NONE, Key::Backspace);
    assert_eq!(field(&stage).0, None);
    assert!(stage.shows("A name is needed"));
}

#[test]
fn only_the_yes_changes_something() {
    for size in [WIDE, PHONE] {
        let mut stage = Stage::new(size);
        stage.button("Change");
        assert_eq!(stage.focused(), "Not now");
        assert!(stage.shows("This is done on desk."));
        for key in [Key::Y, Key::A, Key::N] {
            stage.key(Modifiers::NONE, key);
        }
        stage.enter();
        assert!(!stage.shows("This is done on desk."), "Enter is Not now");
        assert_eq!(stage.said(), "");
        stage.button("Change");
        stage.key(Modifiers::NONE, Key::Escape);
        assert!(!stage.shows("This is done on desk."));
        assert_eq!(stage.said(), "");
        stage.button("Change");
        stage.button("No");
        stage.button("Change");
        stage.button("Yes, change it");
        assert_eq!(stage.said(), "no,yes");
    }
}

#[test]
fn what_cannot_be_undone_needs_its_name() {
    let mut stage = Stage::new(PHONE);
    stage.button("Leave");
    let yes = |stage: &Stage| {
        let node = stage.0.get_by_label("Leave the room");
        node.accesskit_node().is_disabled()
    };
    assert!(yes(&stage));
    stage
        .0
        .get_by_role_and_label(Role::TextInput, "Type shop to go on")
        .click();
    stage.settle();
    stage.write("shop");
    assert!(!yes(&stage));
    stage.button("Leave the room");
    assert_eq!(stage.said(), "left");
}

#[test]
fn roles_and_steps_do_not_need_their_colours() {
    let mut stage = Stage::new(WIDE);
    stage.press(Role::CheckBox, "tester");
    stage.press(Role::CheckBox, "worker");
    assert_eq!(stage.gallery().roles, ["tester"]);
    stage.press(Role::ListItem, "Tasks");
    let now = stage.0.get_by_role_and_label(Role::Heading, "Key, Problem");
    let current = now.accesskit_node().data().aria_current();
    assert_eq!(current, Some(AriaCurrent::Step));
    assert!(stage.shows("Address, Done"));
}

#[test]
fn versions_are_dealt_with_together_or_one_by_one() {
    for size in [WIDE, PHONE] {
        let mut stage = Stage::new((size.0, 2600.0));
        for name in [
            "Update build-box",
            "Try again to update studio",
            "Ask Ann to update tablet",
            "Not now",
            "Update all to 0.4.0",
        ] {
            stage.button(name);
        }
        let said = "one build-box,one studio,ask tablet,later,all";
        assert_eq!(stage.said(), said);
        assert!(stage.shows("2 messages wait until laptop has 0.4.0"));
    }
}

#[test]
fn what_was_removed_comes_back() {
    for size in [WIDE, PHONE] {
        let mut stage = Stage::new(size);
        let remove = |stage: &mut Stage| {
            stage.button("More for @shop");
            stage.press(Role::MenuItem, "Remove conversation");
        };
        remove(&mut stage);
        assert_eq!(stage.focused(), "Undo");
        stage.enter();
        assert_eq!(stage.said(), "removed,undone");
        assert!(!stage.shows("Conversation with @shop removed"));
        remove(&mut stage);
        stage.key(Modifiers::NONE, Key::Escape);
        assert!(!stage.shows("Conversation with @shop removed"));
        remove(&mut stage);
        // It goes by itself. A frame of the harness is a quarter of a second.
        for _ in 0..80 {
            stage.0.step();
        }
        assert!(!stage.shows("Conversation with @shop removed"));
        assert_eq!(stage.said(), "removed,removed");
    }
}

/// Everything that can be used has a name of its own.
#[test]
fn no_two_controls_have_the_same_name() {
    let stage = Stage::new((1280.0, 2600.0));
    let used = By::new().predicate(|node| {
        let roles = [
            Role::Button,
            Role::TextInput,
            Role::CheckBox,
            Role::ListItem,
        ];
        roles.contains(&node.role())
    });
    let mut names: Vec<_> = stage
        .0
        .query_all(used)
        .map(|node| node.accesskit_node().label().unwrap_or_default())
        .collect();
    assert!(names.len() > 20 && names.iter().all(|name| !name.is_empty()));
    names.sort();
    let count = names.len();
    names.dedup();
    assert_eq!(names.len(), count, "{names:?}");
}
