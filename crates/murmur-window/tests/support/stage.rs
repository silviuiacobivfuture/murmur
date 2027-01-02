//! Runs the window off-screen against a fake daemon.

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use eframe::egui::{
    Key, Modifiers, OutputCommand, UiBuilder, ViewportCommand, accesskit::Role, vec2,
};
use egui_kittest::{
    Harness, HarnessBuilder,
    kittest::{By, Queryable},
};
use murmur_proto::Request;
use murmur_window::{App, Copied, Options};

use super::{Fake, State};

/// What the window says while the daemon is away.
pub const LOST: &str = "Not connected";

/// The parts of the page of a room that are closed at first.
pub const FOLDED: [&str; 7] = [
    "People",
    "Machines and phones",
    "What it is for",
    "New leads",
    "Networks",
    "Storage",
    "Name and leaving",
];

/// What the clipboard of the system has, beyond the toolkit of the window.
pub static COPIED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn copied() -> Copied {
    Copied::Files(COPIED.lock().unwrap().clone())
}

pub struct Stage {
    pub window: Harness<'static, Option<App>>,
    pub daemon: Option<Fake>,
    pub folder: tempfile::TempDir,
    pub wishes: Arc<Mutex<Wishes>>,
}

/// What the window asked of the desktop. The harness carries it out at once,
/// so it is noted in the frame where it happens.
/// Only pictures use the fonts of this machine, so that a sign that is missing
/// elsewhere fails here too.
pub static SYSTEM_FONTS: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
pub struct Wishes {
    pub close: bool,
    pub copied: Vec<String>,
    /// In the browser.
    pub opened: Vec<String>,
}

/// Windows has pipes with names instead of files.
fn socket_in(folder: &Path) -> PathBuf {
    if cfg!(windows) {
        let name = folder.file_name().unwrap().to_string_lossy();
        return format!(r"\\.\pipe\murmur-window-{name}").into();
    }
    folder.join("daemon.sock")
}

impl Stage {
    pub fn new(state: Option<State>, size: (f32, f32)) -> Self {
        Self::build(state, size, |builder| builder)
    }

    pub fn build(
        state: Option<State>,
        size: (f32, f32),
        adjust: impl FnOnce(HarnessBuilder<Option<App>>) -> HarnessBuilder<Option<App>>,
    ) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let socket = socket_in(folder.path());
        let daemon = state.map(|state| Fake::start(socket.clone(), state));
        let options = Options {
            socket,
            preferences: Some(folder.path().join("window.json")),
            downloads: "/home/dev/Downloads".into(),
            hotkeys: vec![("Super+Alt+Shift+C".into(), "Share what you copied")],
            copied,
            key: Default::default(),
        };
        let wishes = Arc::new(Mutex::new(Wishes::default()));
        let noted = wishes.clone();
        // The time of the window goes on with its frames, as on a real screen, and never
        // with the clock. The harness would take a quarter of a second for each.
        let builder = Harness::builder()
            .with_size(vec2(size.0, size.1))
            .with_step_dt(1.0 / 60.0);
        let window = adjust(builder).build_ui_state(
            move |ui, app: &mut Option<App>| {
                let app = app.get_or_insert_with(|| {
                    if !SYSTEM_FONTS.load(Ordering::Relaxed) {
                        murmur_window::use_own_fonts_only(ui.ctx());
                    }
                    App::new(ui.ctx(), options.clone()).unwrap()
                });
                // The real window has no margin around the root.
                let all = ui.ctx().content_rect();
                let mut root = ui.new_child(UiBuilder::new().max_rect(all));
                root.set_clip_rect(all);
                app.ui(&mut root);
                let mut wishes = noted.lock().unwrap();
                wishes.close |= ui
                    .ctx()
                    .viewport(|v| v.commands.contains(&ViewportCommand::Close));
                ui.ctx().output(|output| {
                    for command in &output.commands {
                        match command {
                            OutputCommand::CopyText(text) => wishes.copied.push(text.clone()),
                            OutputCommand::OpenUrl(link) => wishes.opened.push(link.url.clone()),
                            _ => {}
                        }
                    }
                });
            },
            None,
        );
        let mut stage = Self {
            window,
            daemon,
            folder,
            wishes,
        };
        stage.settle();
        stage
    }

    pub fn socket(&self) -> PathBuf {
        socket_in(self.folder.path())
    }

    /// Lets the background thread and the window catch up with each other.
    pub fn settle(&mut self) {
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(12));
            self.window.step();
        }
    }

    pub fn shows(&self, text: &str) -> bool {
        self.window
            .query_all_by_label_contains(text)
            .next()
            .is_some()
    }

    /// Whether something is explained with this.
    pub fn describes(&self, text: &str) -> bool {
        let told = By::new().predicate(|node| {
            let about = node.description();
            about.is_some_and(|about| about.contains(text))
        });
        self.window.query_all(told).next().is_some()
    }

    /// Whether a text field holds this.
    pub fn holds(&self, text: &str) -> bool {
        let filled = By::new().predicate(|node| {
            matches!(node.role(), Role::TextInput | Role::MultilineTextInput)
                && node.value().is_some_and(|value| value.contains(text))
        });
        self.window.query_all(filled).next().is_some()
    }

    /// Everything the window asked the daemon to do, oldest first.
    pub fn seen(&self) -> Vec<Request> {
        self.daemon
            .as_ref()
            .map(|daemon| daemon.state.lock().unwrap().seen.clone())
            .unwrap_or_default()
    }

    /// Closes the window, as when it is hidden. The next frame opens it.
    pub fn close(&mut self) {
        if let Some(app) = self.window.state_mut().take() {
            app.keep_drafts();
        }
    }

    /// Closes the window and opens it again.
    pub fn reopen(&mut self) {
        self.close();
        self.settle();
        self.settle();
    }

    /// Stops the daemon and starts another one with the same state.
    pub fn restart(&mut self, while_down: impl FnOnce(&mut Self)) {
        let state = self.daemon.take().unwrap().state.clone();
        self.wait_for(LOST);
        while_down(self);
        self.daemon = Some(Fake::share(self.socket(), state));
        self.wait_until_connected();
        self.settle();
    }

    /// The window says nothing while it is connected.
    pub fn wait_until_connected(&mut self) {
        let start = Instant::now();
        // Before the first status, a window without a daemon says it in other words.
        let is_away = |stage: &Self| {
            let words = [LOST, "Connecting", "The murmur daemon is not answering"];
            words.iter().any(|words| stage.shows(words))
        };
        while is_away(self) {
            assert!(start.elapsed() < Duration::from_secs(8), "not connected");
            std::thread::sleep(Duration::from_millis(10));
            self.window.step();
        }
        self.settle();
    }

    pub fn wait_for(&mut self, text: &str) {
        let start = Instant::now();
        while !self.shows(text) {
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "{text:?} did not appear"
            );
            std::thread::sleep(Duration::from_millis(10));
            self.window.step();
        }
    }

    /// For what has to go by itself, once an answer arrived.
    pub fn wait_until_gone(&mut self, text: &str) {
        let start = Instant::now();
        while self.shows(text) {
            assert!(start.elapsed() < Duration::from_secs(30), "{text:?} stays");
            std::thread::sleep(Duration::from_millis(10));
            self.window.step();
        }
    }

    pub fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.window.key_press_modifiers(modifiers, key);
        self.window.step();
        self.settle();
    }

    pub fn key(&mut self, key: Key) {
        self.press(Modifiers::NONE, key);
    }

    pub fn ctrl(&mut self, key: Key) {
        self.press(Modifiers::COMMAND, key);
    }

    /// Opens a view by its name, as the navigation leads there.
    pub fn view(&mut self, name: &str) {
        let (key, is_part) = match name {
            "Inbox" => (Key::Num1, false),
            "Agents" => (Key::Num4, false),
            "Tasks" => (Key::Num3, false),
            "Chats" => (Key::Num2, false),
            "Rooms" => (Key::Num5, false),
            "Machines" => (Key::Num6, false),
            "Clipboard" | "Items" => (Key::Num7, name == "Items"),
            "Transfers" => (Key::Num7, true),
            "Settings" => (Key::Num8, false),
            other => panic!("no view is called {other}"),
        };
        self.ctrl(key);
        if is_part {
            let part = Role::RadioButton;
            self.window.get_by_role_and_label(part, name).click();
            self.settle();
        }
    }

    /// Opens the page of the shown room, with all of its parts.
    pub fn room(&mut self, name: &str) {
        self.view("Rooms");
        self.reach(&format!("Open {name}, "));
        for part in FOLDED {
            self.reach(&format!("Open {part}: "));
        }
    }

    pub fn write(&mut self, text: &str) {
        self.window.event(eframe::egui::Event::Text(text.into()));
        self.settle();
    }

    /// Shows the work of an agent.
    pub fn open_work(&mut self, who: &str) {
        let app = self.window.state_mut().as_mut().unwrap();
        app.open_work(who.parse().unwrap());
        self.settle();
    }

    /// Shows what an agent may do and who may reach it.
    pub fn about(&mut self, who: &str) {
        self.open_work(who);
        self.click("Its settings");
        self.settle();
    }

    /// Opens or closes a line whose name begins like this.
    pub fn press_line(&mut self, name: &str) {
        let line = By::new().predicate(|node| {
            node.role() == Role::Button && node.label().is_some_and(|label| label.starts_with(name))
        });
        self.window.query_all(line).next().expect(name).click();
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

    /// Chooses one of the answers on offer, whose name begins like this.
    pub fn tick(&mut self, name: &str) {
        let offer = By::new().predicate(|node| {
            let is_offer = matches!(node.role(), Role::RadioButton | Role::CheckBox);
            is_offer && node.label().is_some_and(|label| label.starts_with(name))
        });
        self.window.get(offer).click();
        self.settle();
    }

    /// Chooses in the first menu whose name begins like this.
    pub fn pick(&mut self, menu: &str, option: &str) {
        self.pick_in_menu(menu, Role::MenuItemRadio, option);
    }

    /// Opens a menu of actions and does one of them.
    pub fn act(&mut self, menu: &str, action: &str) {
        self.pick_in_menu(menu, Role::MenuItem, action);
    }

    fn pick_in_menu(&mut self, menu: &str, role: Role, name: &str) {
        self.reach(menu);
        self.window.get_by_role_and_label(role, name).click();
        self.settle();
    }

    /// Clicks the first widget with exactly this name.
    pub fn click(&mut self, label: &str) {
        self.window.get_all_by_label(label).next().unwrap().click();
        self.settle();
    }
}
