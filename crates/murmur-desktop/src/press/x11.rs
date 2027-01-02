//! X11: the XTEST extension, which every server has.

use std::{thread, time::Duration};

use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        xproto::{
            AtomEnum, ConnectionExt as _, KEY_PRESS_EVENT, KEY_RELEASE_EVENT, Keycode, Keysym,
            Window,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

use super::{Act, Down, Focus, Key, RELEASE, Unpressed, keys, programs, wait_for_release};
use crate::x11::{self, XError};

const INSERT: Keysym = 0xff63;
const C: Keysym = 0x63;
const V: Keysym = 0x76;

fn symbol(key: Key) -> Keysym {
    match key {
        Key::Control => 0xffe3,
        Key::Shift => 0xffe1,
        Key::Command => 0xffeb,
        Key::Insert => INSERT,
        Key::C => C,
        Key::V => V,
    }
}

/// Shift, Control, Alt, Super and AltGr. Caps Lock and Num Lock do not matter.
const MODIFIERS: u16 = 1 | 4 | 8 | 64 | 128;
/// Some programs lose keys that come all at once.
const BETWEEN: Duration = Duration::from_millis(8);
/// More windows inside each other than any program has.
const DEEPEST: usize = 32;

impl From<XError> for Unpressed {
    fn from(error: XError) -> Self {
        Self::Failed(error.0)
    }
}

fn connect(display: Option<&str>) -> Result<(RustConnection, Window), Unpressed> {
    let connected = x11::connect(display);
    connected.map_err(|error| Unpressed::Failed(error.to_string()))
}

pub(super) fn focus(display: Option<&str>) -> Result<Focus, Unpressed> {
    let (connection, root) = connect(display)?;
    find(&connection, root)?.ok_or(Unpressed::NoFocus)
}

fn find(connection: &RustConnection, root: Window) -> Result<Option<Focus>, XError> {
    let active = x11::atom(connection, "_NET_ACTIVE_WINDOW")?;
    let active = x11::values(connection, root, active)?.first().copied();
    let mut window = match active.filter(|window| *window != NONE) {
        Some(window) => window,
        // A desktop without a window manager. 1 stands for the window under the pointer.
        None => connection.get_input_focus()?.reply()?.focus,
    };
    for _ in 0..DEEPEST {
        if window == NONE || window == 1 || window == root {
            break;
        }
        if let Some((name, class)) = names(connection, window)? {
            return Ok(Some(Focus {
                id: window.into(),
                kind: programs::kind([name.as_str(), &class]),
                program: crate::text::one_line(&class, 40),
            }));
        }
        // Programs give the focus to a window inside the one that has the name.
        window = connection.query_tree(window)?.reply()?.parent;
    }
    Ok(None)
}

/// The two names in `WM_CLASS`.
fn names(connection: &RustConnection, window: Window) -> Result<Option<(String, String)>, XError> {
    let (property, kind) = (AtomEnum::WM_CLASS, AtomEnum::STRING);
    let asked = connection.get_property(false, window, property, kind, 0, 256)?;
    let value = asked.reply()?.value;
    let mut names = value
        .split(|byte| *byte == 0)
        .map(|name| String::from_utf8_lossy(name).into_owned());
    Ok(names.next().filter(|name| !name.is_empty()).map(|name| {
        let class = names.next().filter(|class| !class.is_empty());
        (name.clone(), class.unwrap_or(name))
    }))
}

pub(super) fn title(focus: &Focus) -> Option<String> {
    let (connection, _) = connect(None).ok()?;
    let window = Window::try_from(focus.id).ok()?;
    let name = x11::atom(&connection, "_NET_WM_NAME").ok()?;
    let kind = x11::atom(&connection, "UTF8_STRING").ok()?;
    let asked = connection.get_property(false, window, name, kind, 0, 256);
    String::from_utf8(asked.ok()?.reply().ok()?.value).ok()
}

pub(super) fn process(focus: &Focus) -> Option<u32> {
    let (connection, _) = connect(None).ok()?;
    let window = Window::try_from(focus.id).ok()?;
    x11::process(&connection, window).ok().flatten()
}

pub(super) fn press(display: Option<&str>, focus: &Focus, act: Act) -> Result<(), Unpressed> {
    let (connection, root) = connect(display)?;
    let version = || -> Result<(), XError> {
        connection.xtest_get_version(2, 2)?.reply()?;
        Ok(())
    };
    if version().is_err() {
        return Err(Unpressed::Impossible);
    }
    wait_for_release(RELEASE, || Ok(down(&connection, root)?))?;
    if find(&connection, root)?.is_none_or(|now| now.id != focus.id) {
        return Err(Unpressed::Moved);
    }
    let keys: Vec<_> = keys(act, focus.kind)
        .iter()
        .map(|key| symbol(*key))
        .collect();
    let codes = codes(&connection, root, &keys)?;
    let codes = codes.ok_or_else(|| Unpressed::Failed("the keyboard has no such key".into()))?;
    Ok(strike(&connection, root, &codes)?)
}

fn down(connection: &RustConnection, root: Window) -> Result<Down, XError> {
    let mask = connection.query_pointer(root)?.reply()?.mask;
    if u16::from(mask) & MODIFIERS != 0 {
        return Ok(Down::Modifier);
    }
    let keys = connection.query_keymap()?.reply()?.keys;
    Ok(match keys.iter().all(|byte| *byte == 0) {
        true => Down::Nothing,
        false => Down::Plain,
    })
}

/// Where these keys are on the keyboard. `None` if one is missing.
fn codes(
    connection: &RustConnection,
    root: Window,
    keys: &[Keysym],
) -> Result<Option<Vec<Keycode>>, XError> {
    let setup = connection.setup();
    let (first, last) = (setup.min_keycode, setup.max_keycode);
    let count = (last - first).saturating_add(1);
    let map = connection.get_keyboard_mapping(first, count)?.reply()?;
    // The layout in use, when the Human has several.
    let state = u16::from(connection.query_pointer(root)?.reply()?.mask);
    let layout = usize::from(state >> 13 & 3);
    let width = usize::from(map.keysyms_per_keycode).max(1);
    let code = |key: &Keysym| code(&map.keysyms, width, layout, *key)?.checked_add(first);
    Ok(keys.iter().map(code).collect())
}

/// Each key has `width` letters, two for each layout. The layout in use comes first: with a
/// Cyrillic one, programs look for the letter in the others.
fn code(letters: &[Keysym], width: usize, layout: usize, key: Keysym) -> Option<u8> {
    let columns = [layout * 2].into_iter().chain((0..width).step_by(2));
    let mut found = columns
        .filter(|column| *column < width)
        .filter_map(|column| {
            let mut keys = letters.chunks(width);
            keys.position(|letters| letters.get(column) == Some(&key))
        });
    u8::try_from(found.next()?).ok()
}

/// What is pressed. Whatever happens, it is released.
struct Pressed<'a> {
    connection: &'a RustConnection,
    root: Window,
    codes: Vec<Keycode>,
}

impl Pressed<'_> {
    fn send(&self, kind: u8, code: Keycode) -> Result<(), XError> {
        let (connection, root) = (self.connection, self.root);
        connection.xtest_fake_input(kind, code, CURRENT_TIME, root, 0, 0, 0)?;
        Ok(connection.flush()?)
    }
}

impl Drop for Pressed<'_> {
    fn drop(&mut self) {
        while let Some(code) = self.codes.pop() {
            let _ = self.send(KEY_RELEASE_EVENT, code);
            thread::sleep(BETWEEN);
        }
        // Waits until the server has done it, since the connection ends now.
        let _ = self.connection.get_input_focus().map(|asked| asked.reply());
    }
}

fn strike(connection: &RustConnection, root: Window, codes: &[Keycode]) -> Result<(), XError> {
    let mut pressed = Pressed {
        connection,
        root,
        codes: Vec::new(),
    };
    for code in codes {
        pressed.codes.push(*code);
        pressed.send(KEY_PRESS_EVENT, *code)?;
        thread::sleep(BETWEEN);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_is_found_in_the_layout_in_use() {
        // Three keys with two layouts: v is on the first key, then on the third.
        let letters = [V, 0x56, C, 0x43, C, 0x43, 0x78, 0x58, 0x78, 0x58, V, 0x56];
        assert_eq!(code(&letters, 4, 0, V), Some(0));
        assert_eq!(code(&letters, 4, 1, V), Some(2));
        // Of a layout that has no such letter, another one helps.
        assert_eq!(code(&letters, 4, 3, V), Some(0));
        assert_eq!(code(&letters, 4, 0, INSERT), None);
    }
}
