//! The keys of herdr: Ctrl+B first, then one of these. Each can be done with
//! the mouse as well, by a button or a menu.

use eframe::egui::{Context, Event, Key, Modifiers, Plugin, Popup, RawInput};

use super::{Mode, actions::Act, commands::COMMANDS, dialogs::Dialog, look, tree::Way};
use crate::{
    app::App,
    kit::marks::{self, Scroll},
    overlays::{Overlay, finder::Finder},
};

/// Takes the keys of a mode before egui sees them, so that they never reach a
/// field, and neither Tab nor Escape moves the focus.
#[derive(Default)]
pub struct Grabber {
    /// Whether the layout is open and no dialog is.
    pub is_ready: bool,
    /// Whether a mode or a menu wants every key.
    pub is_grabbing: bool,
    /// What is marked can still be copied.
    pub lets_copy: bool,
    taken: Vec<Event>,
    /// Came after the mode had ended.
    back: Vec<Event>,
}

impl Plugin for Grabber {
    fn debug_name(&self) -> &'static str {
        "herdr"
    }

    fn input_hook(&mut self, _: &Context, input: &mut RawInput) {
        if !self.is_ready && self.back.is_empty() {
            return;
        }
        let mut events = std::mem::take(&mut self.back);
        events.append(&mut input.events);
        let mut is_grabbing = self.is_grabbing && self.is_ready;
        for event in events {
            is_grabbing |= self.is_ready && is_prefix(&event);
            let is_for_keys = match &event {
                Event::Copy => !self.lets_copy,
                Event::Key { .. } | Event::Text(_) | Event::Paste(_) | Event::Cut => true,
                _ => false,
            };
            match is_grabbing && is_for_keys {
                true => self.taken.push(event),
                false => input.events.push(event),
            }
        }
    }

    fn on_end_pass(&mut self, ui: &mut eframe::egui::Ui) {
        if look::is_on(ui) {
            look::square(ui.ctx());
        }
    }
}

fn is_prefix(event: &Event) -> bool {
    let Event::Key {
        key: Key::B,
        pressed: true,
        modifiers,
        ..
    } = event
    else {
        return false;
    };
    modifiers.ctrl && !modifiers.shift && !modifiers.alt && !modifiers.mac_cmd
}

fn is_modifier(key: Key) -> bool {
    let name = key.name();
    let begins = ["Shift", "Control", "Alt", "Super", "CapsLock"];
    begins.iter().any(|begin| name.starts_with(begin))
}

/// Such as `shift+x`. A sign like ? is only itself.
fn name_of(key: Key, modifiers: Modifiers) -> String {
    let (name, is_sign) = match key {
        Key::ArrowLeft => ("left", false),
        Key::ArrowRight => ("right", false),
        Key::ArrowUp => ("up", false),
        Key::ArrowDown => ("down", false),
        // egui names it by a longer sign.
        Key::Minus => ("-", true),
        _ => {
            let name = key.symbol_or_name();
            let is_letter = name.chars().all(|c| c.is_ascii_alphabetic());
            (name, !is_letter)
        }
    };
    let control = if modifiers.ctrl { "ctrl+" } else { "" };
    let shift = if modifiers.shift && !is_sign {
        "shift+"
    } else {
        ""
    };
    format!("{control}{shift}{}", name.to_lowercase())
}

fn way(name: &str) -> Option<Way> {
    match name {
        "h" | "left" => Some(Way::Left),
        "j" | "down" => Some(Way::Down),
        "k" | "up" => Some(Way::Up),
        "l" | "right" => Some(Way::Right),
        _ => None,
    }
}

fn digit(name: &str) -> Option<usize> {
    let number = name.parse::<usize>().ok()?;
    (1..=9).contains(&number).then_some(number - 1)
}

impl App {
    /// Whether keys came that egui was not told of.
    pub(crate) fn herdr_keys_came(&self, ctx: &Context) -> bool {
        ctx.with_plugin(|grabber: &mut Grabber| !grabber.taken.is_empty())
            .unwrap_or(false)
    }

    fn is_grabbing(&self) -> bool {
        self.herdr.is_open
            && self.overlay.is_none()
            && (self.herdr.mode != Mode::Usual || self.herdr.menu.is_some())
    }

    /// Tells the grabber what the next keys are for.
    pub(crate) fn note_grabbing(&self, ctx: &Context) {
        let (is_grabbing, is_copy) = (self.is_grabbing(), self.herdr.mode == Mode::Copy);
        let is_ready = self.herdr.is_open && self.overlay.is_none();
        ctx.with_plugin(|grabber: &mut Grabber| {
            grabber.is_ready = is_ready;
            grabber.is_grabbing = is_grabbing;
            grabber.lets_copy = is_copy;
        });
    }

    /// Does what the keys say that were taken. The first that is not for a mode
    /// and all after it go where they would have gone.
    pub(crate) fn herdr_keys(&mut self, ctx: &Context) {
        let taken = ctx.with_plugin(|grabber: &mut Grabber| std::mem::take(&mut grabber.taken));
        let mut events = taken.unwrap_or_default().into_iter();
        // The text that belongs to a key follows it.
        let mut skips_text = false;
        while let Some(event) = events.next() {
            let is_text = matches!(event, Event::Text(_));
            if is_text && std::mem::take(&mut skips_text) {
                continue;
            }
            let is_for_us = self.overlay.is_none() && (self.is_grabbing() || is_prefix(&event));
            if !is_for_us {
                let back: Vec<_> = std::iter::once(event).chain(events).collect();
                ctx.with_plugin(|grabber: &mut Grabber| grabber.back = back);
                ctx.request_repaint();
                return;
            }
            match event {
                // They come before the key they belong to.
                Event::Key { key, .. } if is_modifier(key) => {}
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    repeat,
                    ..
                } => {
                    skips_text = true;
                    let is_held = repeat && is_prefix(&event);
                    if !is_held {
                        self.herdr_key(ctx, key, modifiers);
                    }
                }
                // Some keyboards write a sign without naming its key.
                Event::Text(sign) if self.herdr.mode == Mode::Prefix => self.prefix_key(&sign),
                Event::Paste(_) | Event::Copy | Event::Cut if self.herdr.mode == Mode::Prefix => {
                    self.set_mode(Mode::Usual);
                }
                _ => {}
            }
        }
    }

    fn herdr_key(&mut self, ctx: &Context, key: Key, modifiers: Modifiers) {
        let name = name_of(key, modifiers);
        if self.herdr.menu.is_some() {
            return self.menu_key(&name);
        }
        if name == "ctrl+b" && !modifiers.alt {
            let mode = match self.herdr.mode {
                Mode::Prefix => Mode::Usual,
                _ => Mode::Prefix,
            };
            return self.set_mode(mode);
        }
        if self.model.status.is_none() {
            return self.set_mode(Mode::Usual);
        }
        match self.herdr.mode {
            Mode::Usual => {}
            Mode::Prefix => self.prefix_key(&name),
            Mode::Navigate => self.navigate_key(&name),
            Mode::Resize => match way(&name) {
                Some(way) => self.resize_way(way),
                None if ["escape", "enter", "r", "q"].contains(&name.as_str()) => {
                    self.set_mode(Mode::Usual);
                }
                None => {}
            },
            Mode::Copy => self.copy_key(ctx, &name),
        }
    }

    fn prefix_key(&mut self, name: &str) {
        self.set_mode(Mode::Usual);
        if let Some(index) = digit(name) {
            return self.go_tab(index);
        }
        if let Some(way) = way(name) {
            return self.focus_way(way);
        }
        if let Some(way) = name.strip_prefix("shift+").and_then(way) {
            return self.swap_way(way);
        }
        // Any other key only ends the mode, so that nothing is typed by mistake.
        let command = COMMANDS.iter().find(|command| command.keys == name);
        if let Some(act) = command.and_then(|command| command.act.clone()) {
            self.herdr_act(act);
        }
    }

    fn navigate_key(&mut self, name: &str) {
        let spaces: Vec<_> = self
            .all_spaces()
            .into_iter()
            .map(|space| space.id)
            .collect();
        let aim = self.herdr.aim.clone();
        let place = spaces.iter().position(|id| Some(id) == aim.as_ref());
        match name {
            "up" | "down" => {
                let next = super::moves::stepped(place.unwrap_or(0), spaces.len(), name == "down");
                self.herdr.aim = spaces.get(next).cloned();
            }
            "tab" => self.herdr_act(Act::Cycle(true)),
            "shift+tab" => self.herdr_act(Act::Cycle(false)),
            "enter" => {
                self.set_mode(Mode::Usual);
                if let Some(aim) = aim {
                    self.go_space(&aim);
                }
                self.give_keys();
            }
            "?" => self.open_dialog(Dialog::keys()),
            "escape" => {
                self.set_mode(Mode::Usual);
                self.give_keys();
            }
            _ => {
                if let Some(way) = way(name) {
                    self.focus_way(way);
                } else if let Some(id) = digit(name).and_then(|index| spaces.get(index)) {
                    self.set_mode(Mode::Usual);
                    self.go_space(id);
                }
            }
        }
    }

    fn copy_key(&mut self, ctx: &Context, name: &str) {
        const EVERYTHING: f32 = 1e7;
        const LINES: f32 = 40.0;
        const PAGE: f32 = 400.0;
        let pane = self.pane_now().filter(|pane| !pane.is_empty());
        let Some(pane) = pane.filter(|_| !["escape", "q", "enter"].contains(&name)) else {
            return self.set_mode(Mode::Usual);
        };
        // The list of a view scrolls by pages of its own.
        let who = self.who_in(&pane);
        let page = who.as_ref().map_or(PAGE, |who| self.feed_height(who));
        let by = match name {
            "j" | "down" => LINES,
            "k" | "up" => -LINES,
            "ctrl+d" => page / 2.0,
            "ctrl+u" => -page / 2.0,
            "ctrl+f" | "pagedown" => page,
            "pageup" => -page,
            "g" | "home" => -EVERYTHING,
            "shift+g" | "end" => EVERYTHING,
            _ => return,
        };
        match who {
            Some(who) => self.scroll_feed(&who, by),
            None => marks::scroll(ctx, Scroll::Lines(by / LINES)),
        }
    }

    /// The keys that count without Ctrl+B. A view has all those of the window.
    pub(crate) fn herdr_shortcuts(&mut self, ctx: &Context) {
        if self.overlay.is_some() || !self.types_beside() {
            return;
        }
        let pressed = |modifiers: Modifiers, key: Key| {
            ctx.input_mut(|input| input.consume_key(modifiers, key))
        };
        if pressed(Modifiers::COMMAND, Key::K) {
            self.overlay = Some(Overlay::Finder(Finder::go_to()));
        } else if pressed(Modifiers::NONE, Key::F1) {
            self.open_dialog(Dialog::keys());
        }
        if pressed(Modifiers::COMMAND, Key::L) {
            self.toggle_lock();
        }
        if pressed(Modifiers::COMMAND, Key::R) {
            self.link.retry();
        }
        if ctx.input(|input| input.key_pressed(Key::Escape)) && !Popup::is_any_open(ctx) {
            if self.herdr.is_drawer {
                self.herdr.is_drawer = false;
                self.shifted();
            } else if self.typing {
                // The first Escape leaves the field.
                self.herdr.wants = Some((self.tab().focus, super::Where::Feed));
            } else if !self.herdr.is_choosing && self.moving.menu.is_none() {
                self.close(ctx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Options, control::IDLE_MILLIS};

    #[test]
    fn keys_of_a_mode_are_input_too_and_the_window_locks_without_any() {
        let ctx = Context::default();
        let folder = tempfile::tempdir().unwrap();
        let preferences = folder.path().join("window.json");
        std::fs::write(&preferences, r#"{"layout":"herdr"}"#).unwrap();
        let options = Options {
            socket: folder.path().join("none.sock"),
            preferences: Some(preferences),
            downloads: folder.path().into(),
            hotkeys: Vec::new(),
            stream: || None,
            copied: || crate::Copied::Nothing,
            key: Default::default(),
        };
        let mut app = App::new(&ctx, options).unwrap();
        let frame = |app: &mut App, key: Option<(Key, Modifiers)>| {
            let events = key.map(|(key, modifiers)| Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            });
            let input = RawInput {
                events: events.into_iter().collect(),
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| app.ui(ui)).textures_delta.clear();
        };
        frame(&mut app, None);
        app.model.unlocked = true;
        for (key, modifiers) in [(Key::B, Modifiers::CTRL), (Key::Y, Modifiers::NONE)] {
            app.link.rewind(IDLE_MILLIS / 2);
            frame(&mut app, Some((key, modifiers)));
            assert!(app.link.touch() < IDLE_MILLIS / 2, "{key:?} was noticed");
        }
        app.model.unlocked = true;
        app.link.rewind(IDLE_MILLIS + 1);
        frame(&mut app, Some((Key::B, Modifiers::CTRL)));
        assert!(!app.model.unlocked);
    }
}
