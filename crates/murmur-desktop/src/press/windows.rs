//! Windows. It takes no keys from murmur for a window that runs as administrator.

use std::path::Path;

use winsafe::{GetAsyncKeyState, HPROCESS, HWND, HwKbMouse, KEYBDINPUT, SendInput, co};

use super::{Act, Down, Focus, Key, RELEASE, Unpressed, keys, programs, wait_for_release};

fn front() -> Result<(HWND, u64), Unpressed> {
    let window = HWND::GetForegroundWindow().ok_or(Unpressed::NoFocus)?;
    let id = window.ptr() as usize;
    Ok((window, u64::try_from(id).unwrap_or_default()))
}

fn process(window: &HWND) -> Result<impl std::ops::Deref<Target = HPROCESS>, co::ERROR> {
    let (_, id) = window.GetWindowThreadProcessId();
    HPROCESS::OpenProcess(co::PROCESS::QUERY_LIMITED_INFORMATION, false, id)
}

pub(super) fn focus() -> Result<Focus, Unpressed> {
    let (window, id) = front()?;
    let class = window.GetClassName().unwrap_or_default();
    let path = process(&window)
        .and_then(|process| process.QueryFullProcessImageName(co::PROCESS_NAME::WIN32))
        .unwrap_or_default();
    let name = Path::new(&path).file_stem().unwrap_or_default();
    let name = name.to_string_lossy();
    let program = if name.is_empty() { &class } else { &*name };
    Ok(Focus {
        id,
        kind: programs::kind([class.as_str(), &name]),
        program: crate::text::one_line(program, 40),
    })
}

pub(super) fn title(focus: &Focus) -> Option<String> {
    let (window, id) = front().ok()?;
    (id == focus.id)
        .then(|| window.GetWindowText().ok())
        .flatten()
}

/// Windows says nothing if it throws the keys away, so this asks before.
fn is_elevated(window: &HWND) -> bool {
    let refused = |error| error == co::ERROR::ACCESS_DENIED;
    match process(window) {
        Ok(process) => process
            .OpenProcessToken(co::TOKEN::QUERY)
            .is_err_and(refused),
        Err(error) => refused(error),
    }
}

pub(super) fn press(focus: &Focus, act: Act) -> Result<(), Unpressed> {
    wait_for_release(RELEASE, || Ok(down()))?;
    let (window, id) = front()?;
    if id != focus.id {
        return Err(Unpressed::Moved);
    }
    if is_elevated(&window) {
        return Err(Unpressed::Elevated);
    }
    let keys = keys(act, focus.kind);
    let pressed = keys.iter().map(|key| event(*key, false));
    let released = keys.iter().rev().map(|key| event(*key, true));
    // All at once, so nothing can come between them and no key stays pressed.
    let all: Vec<_> = pressed.chain(released).collect();
    let sent = SendInput(&all).map_err(|error| Unpressed::Failed(error.to_string()))?;
    match usize::try_from(sent).is_ok_and(|sent| sent == all.len()) {
        true => Ok(()),
        false => Err(Unpressed::Failed(
            "Windows took only some of the keys".into(),
        )),
    }
}

fn event(key: Key, is_up: bool) -> HwKbMouse {
    let code = match key {
        Key::Control => co::VK::CONTROL,
        Key::Shift => co::VK::SHIFT,
        Key::Command => co::VK::LWIN,
        Key::Insert => co::VK::INSERT,
        Key::C => co::VK::CHAR_C,
        Key::V => co::VK::CHAR_V,
    };
    let mut flags = co::KEYEVENTF::NoValue;
    if key == Key::Insert {
        // Else it is the one of the number pad.
        flags |= co::KEYEVENTF::EXTENDEDKEY;
    }
    if is_up {
        flags |= co::KEYEVENTF::KEYUP;
    }
    HwKbMouse::Kb(KEYBDINPUT {
        wVk: code,
        dwFlags: flags,
        ..Default::default()
    })
}

fn down() -> Down {
    let is_down = |keys: &[co::VK]| keys.iter().any(|key| GetAsyncKeyState(*key));
    use co::VK;
    if is_down(&[VK::CONTROL, VK::SHIFT, VK::MENU, VK::LWIN, VK::RWIN]) {
        return Down::Modifier;
    }
    match is_down(&[VK::CHAR_C, VK::CHAR_V]) {
        true => Down::Plain,
        false => Down::Nothing,
    }
}
