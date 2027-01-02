//! Wayland, where the desktop has two protocols of wlroots: one says which window is in
//! front, the other is a keyboard for programs. sway and Hyprland have both. GNOME and KDE
//! have neither for a program like this, so there the Human pastes by themselves.

use std::{
    collections::HashMap,
    io::Write,
    os::fd::AsFd,
    sync::{Mutex, PoisonError},
    thread,
    time::{Duration, Instant},
};

use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_keyboard::KeymapFormat,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use wayland_protocols_wlr::foreign_toplevel::v1::client::{
    zwlr_foreign_toplevel_handle_v1::{self as handle, ZwlrForeignToplevelHandleV1},
    zwlr_foreign_toplevel_manager_v1::{
        self as manager, EVT_TOPLEVEL_OPCODE, ZwlrForeignToplevelManagerV1,
    },
};

use super::{Act, Focus, Key, Unpressed, keys, programs};

/// Some programs lose keys that come all at once.
const BETWEEN: Duration = Duration::from_millis(8);
/// `activated` in the list of states.
const IN_FRONT: u32 = 2;
/// As `xkbcommon` numbers them in the keymap below.
const SHIFT: u32 = 1;
const CONTROL: u32 = 4;

/// Only the keys that are pressed here, with the numbers that a real keyboard has. So the
/// layout of the Human does not matter.
const KEYMAP: &str = r#"xkb_keymap {
xkb_keycodes "murmur" {
minimum = 8; maximum = 255;
<LCTL> = 37; <LFSH> = 50; <AB03> = 54; <AB04> = 55; <INS> = 118;
};
xkb_types "murmur" { include "complete" };
xkb_compatibility "murmur" { include "complete" };
xkb_symbols "murmur" {
key <LCTL> { [ Control_L ] };
key <LFSH> { [ Shift_L ] };
key <AB03> { [ c, C ] };
key <AB04> { [ v, V ] };
key <INS> { [ Insert ] };
modifier_map Shift { <LFSH> };
modifier_map Control { <LCTL> };
};
};
"#;

/// As the kernel numbers the keys, which is 8 less than in the keymap. With the modifier
/// that the key stands for.
fn number(key: Key) -> (u32, u32) {
    match key {
        // No program on Wayland copies with Command, and `keys` never names it here.
        Key::Control | Key::Command => (29, CONTROL),
        Key::Shift => (42, SHIFT),
        Key::C => (46, 0),
        Key::V => (47, 0),
        Key::Insert => (110, 0),
    }
}

#[derive(Debug, Clone, Default)]
struct Toplevel {
    program: String,
    in_front: bool,
}

#[derive(Default)]
struct State {
    windows: HashMap<u32, Toplevel>,
}

impl State {
    fn focus(&self) -> Option<Focus> {
        let (id, window) = self.windows.iter().find(|(_, window)| window.in_front)?;
        Some(Focus {
            id: u64::from(*id),
            kind: programs::kind([window.program.as_str()]),
            program: crate::text::one_line(&window.program, 40),
        })
    }
}

struct Wayland {
    queue: EventQueue<State>,
    state: State,
    seat: WlSeat,
    keyboards: ZwpVirtualKeyboardManagerV1,
}

/// A window has the same number only while one connection is open. So it stays open from
/// the press of the hotkey to the press of the keys.
static OPEN: Mutex<Option<Wayland>> = Mutex::new(None);

fn failed(error: impl ToString) -> Unpressed {
    Unpressed::Failed(error.to_string())
}

impl Wayland {
    fn open() -> Result<Self, Unpressed> {
        let connection = Connection::connect_to_env().map_err(failed)?;
        let (globals, mut queue) = registry_queue_init::<State>(&connection).map_err(failed)?;
        let handle = queue.handle();
        let missing = |_| Unpressed::Impossible;
        let seat = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
        let keyboards = globals.bind(&handle, 1..=1, ()).map_err(missing)?;
        let _windows: ZwlrForeignToplevelManagerV1 =
            globals.bind(&handle, 1..=3, ()).map_err(missing)?;
        let mut state = State::default();
        // The first answer names the windows, the second one says what they are.
        queue.roundtrip(&mut state).map_err(failed)?;
        queue.roundtrip(&mut state).map_err(failed)?;
        Ok(Self {
            queue,
            state,
            seat,
            keyboards,
        })
    }

    fn strike(&mut self, keys: &[Key]) -> Result<(), Unpressed> {
        let handle = self.queue.handle();
        let mut file = tempfile::tempfile().map_err(failed)?;
        // It ends with a zero byte, which counts.
        let keymap = [KEYMAP.as_bytes(), &[0]].concat();
        file.write_all(&keymap).map_err(failed)?;
        let size = u32::try_from(keymap.len()).map_err(failed)?;
        let keyboard = self
            .keyboards
            .create_virtual_keyboard(&self.seat, &handle, ());
        keyboard.keymap(KeymapFormat::XkbV1.into(), file.as_fd(), size);
        // A desktop that does not allow it ends the connection here, before any key.
        self.queue.roundtrip(&mut self.state).map_err(failed)?;
        let mut pressed = Pressed {
            keyboard,
            queue: &self.queue,
            begun: Instant::now(),
            keys: Vec::new(),
        };
        for key in keys {
            pressed.keys.push(*key);
            pressed.send(*key, true);
        }
        drop(pressed);
        // Waits until the desktop has done it.
        let done = self.queue.roundtrip(&mut self.state);
        done.map(|_| ()).map_err(failed)
    }
}

/// What is pressed. Whatever happens, it is released.
struct Pressed<'a> {
    keyboard: ZwpVirtualKeyboardV1,
    queue: &'a EventQueue<State>,
    begun: Instant,
    keys: Vec<Key>,
}

impl Pressed<'_> {
    fn send(&self, key: Key, is_down: bool) {
        let time = u32::try_from(self.begun.elapsed().as_millis()).unwrap_or_default();
        self.keyboard.key(time, number(key).0, is_down.into());
        self.keyboard.modifiers(modifiers(&self.keys), 0, 0, 0);
        // If the desktop is gone, the next question to it says so.
        let _ = self.queue.flush();
        thread::sleep(BETWEEN);
    }
}

impl Drop for Pressed<'_> {
    fn drop(&mut self) {
        while let Some(key) = self.keys.pop() {
            self.send(key, false);
        }
        self.keyboard.destroy();
    }
}

fn modifiers(keys: &[Key]) -> u32 {
    keys.iter().fold(0, |all, key| all | number(*key).1)
}

/// `None` if murmur can press keys here.
pub(super) fn problem() -> Option<Unpressed> {
    Wayland::open().err()
}

pub(super) fn focus() -> Result<Focus, Unpressed> {
    let wayland = Wayland::open()?;
    let focus = wayland.state.focus().ok_or(Unpressed::NoFocus);
    *OPEN.lock().unwrap_or_else(PoisonError::into_inner) = Some(wayland);
    focus
}

/// The keyboard of murmur has its own modifiers, so the keys that the Human still holds
/// change nothing. No program can ask for them here.
pub(super) fn press(focus: &Focus, act: Act) -> Result<(), Unpressed> {
    let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
    let wayland = open.as_mut().ok_or(Unpressed::NoFocus)?;
    let Wayland { queue, state, .. } = wayland;
    queue.roundtrip(state).map_err(failed)?;
    if state.focus().is_none_or(|now| now.id != focus.id) {
        return Err(Unpressed::Moved);
    }
    wayland.strike(keys(act, focus.kind))
}

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<ZwlrForeignToplevelManagerV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &ZwlrForeignToplevelManagerV1,
        event: manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let manager::Event::Toplevel { toplevel } = event {
            let id = toplevel.id().protocol_id();
            state.windows.insert(id, Toplevel::default());
        }
    }

    event_created_child!(State, ZwlrForeignToplevelManagerV1, [
        EVT_TOPLEVEL_OPCODE => (ZwlrForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ZwlrForeignToplevelHandleV1, ()> for State {
    fn event(
        state: &mut Self,
        window: &ZwlrForeignToplevelHandleV1,
        event: handle::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = window.id().protocol_id();
        let Some(known) = state.windows.get_mut(&id) else {
            return;
        };
        match event {
            handle::Event::AppId { app_id } => known.program = app_id,
            handle::Event::State { state } => known.in_front = is_in_front(&state),
            // Its number is not given to another window, since it is never given back.
            handle::Event::Closed => {
                state.windows.remove(&id);
            }
            _ => {}
        }
    }
}

/// The states are numbers of four bytes each.
fn is_in_front(states: &[u8]) -> bool {
    let mut all = states.as_chunks::<4>().0.iter();
    all.any(|state| u32::from_ne_bytes(*state) == IN_FRONT)
}

delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_in_front_is_the_one_with_that_state() {
        let states =
            |all: &[u32]| -> Vec<u8> { all.iter().flat_map(|state| state.to_ne_bytes()).collect() };
        assert!(is_in_front(&states(&[0, 2])));
        assert!(!is_in_front(&states(&[0, 1, 3])));
        assert!(!is_in_front(&[]));
        let mut state = State::default();
        assert_eq!(state.focus(), None);
        for (id, program, in_front) in [(5, "foot", false), (6, "XTerm", true)] {
            let program = program.into();
            state.windows.insert(id, Toplevel { program, in_front });
        }
        let focus = state.focus().unwrap();
        assert_eq!((focus.id, focus.kind), (6, programs::Kind::OldTerminal));
    }

    #[test]
    fn each_key_is_in_the_keymap() {
        for key in [Key::Control, Key::Shift, Key::C, Key::V, Key::Insert] {
            let code = format!("> = {};", number(key).0 + 8);
            assert!(KEYMAP.contains(&code), "{key:?}");
        }
        assert_eq!(modifiers(&[Key::Control, Key::Shift, Key::V]), 5);
    }
}
