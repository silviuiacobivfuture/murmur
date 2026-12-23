//! Hotkeys registered with the system, on macOS, Windows and X11 without i3.

use std::sync::{Mutex, PoisonError};

use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};

use super::{Action, Combo, Hotkeys};
use crate::DesktopError;

/// The hotkeys stay registered while this exists.
///
/// macOS needs this to be created on the main thread and Windows on any one
/// thread, and that thread must then run the system's event loop.
pub struct NativeHotkeys {
    _manager: GlobalHotKeyManager,
}

/// global-hotkey accepts one handler for the whole process, so it looks here.
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

struct Active {
    ids: Vec<(u32, Action)>,
    pressed: Box<dyn Fn(Action) + Send>,
}

impl NativeHotkeys {
    /// Registers all hotkeys, or none if one is not available. `pressed` is
    /// called once for each press and should return quickly.
    pub fn register(
        hotkeys: &Hotkeys,
        pressed: impl Fn(Action) + Send + 'static,
    ) -> Result<Self, DesktopError> {
        hotkeys.validate()?;
        let manager =
            GlobalHotKeyManager::new().map_err(|error| DesktopError::Hotkeys(error.to_string()))?;
        let mut ids = Vec::new();
        for action in Action::ALL {
            let combo = hotkeys.get(action);
            let hotkey = convert(combo)?;
            manager.register(hotkey).map_err(|error| match error {
                global_hotkey::Error::AlreadyRegistered(_) => DesktopError::HotkeyTaken {
                    combo: combo.to_string(),
                    by: "another program".into(),
                },
                other => DesktopError::Hotkeys(format!("{combo}: {other}")),
            })?;
            ids.push((hotkey.id(), action));
        }
        *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Active {
            ids,
            pressed: Box::new(pressed),
        });
        GlobalHotKeyEvent::set_event_handler(Some(on_event));
        Ok(Self { _manager: manager })
    }
}

impl Drop for NativeHotkeys {
    fn drop(&mut self) {
        *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

fn on_event(event: GlobalHotKeyEvent) {
    if event.state != HotKeyState::Pressed {
        return;
    }
    let active = ACTIVE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(Active { ids, pressed }) = active.as_ref()
        && let Some((_, action)) = ids.iter().find(|(id, _)| *id == event.id)
    {
        pressed(*action);
    }
}

fn convert(combo: &Combo) -> Result<HotKey, DesktopError> {
    combo
        .for_system()
        .parse()
        .map_err(|error| DesktopError::Hotkeys(format!("{combo}: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_can_be_registered() {
        let names = (1..=24).map(|n| format!("F{n}"));
        let names = names.chain(('A'..='Z').chain('0'..='9').map(String::from));
        let named = (0..=255).filter_map(super::super::Key::from_keycode);
        let combos = names
            .map(|name| format!("Ctrl+Alt+Shift+Super+{name}"))
            .chain(named.map(|key| format!("Ctrl+{}", key.0)));
        for text in combos {
            let combo: Combo = text.parse().unwrap();
            assert!(convert(&combo).is_ok(), "{text}");
        }
    }
}
