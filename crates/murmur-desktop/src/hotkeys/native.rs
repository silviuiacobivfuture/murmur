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
    /// Of the second set, those that another program has.
    pub missing: Vec<Action>,
    _manager: GlobalHotKeyManager,
}

/// Registers the hotkeys and calls `pressed` for each press, while `go_on` says
/// so. It is asked every second or so. `ready` gets those of the second set that
/// another program has. Must be called on the main thread.
pub fn listen(
    hotkeys: &Hotkeys,
    ready: impl FnOnce(Vec<Action>),
    pressed: impl Fn(Action) + Send + 'static,
    go_on: impl Fn() -> bool,
) -> Result<(), DesktopError> {
    #[cfg(any(target_os = "macos", windows))]
    return events::run(|| NativeHotkeys::register(hotkeys, pressed), ready, go_on);
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        // On X11 the presses arrive on a thread of their own.
        let registered = NativeHotkeys::register(hotkeys, pressed)?;
        ready(registered.missing.clone());
        while go_on() {
            std::thread::sleep(LOOK);
        }
        Ok(())
    }
}

/// How often to see whether to go on.
const LOOK: std::time::Duration = std::time::Duration::from_secs(1);

/// Both systems tell a program about its hotkeys only while it handles events.
#[cfg(any(target_os = "macos", windows))]
mod events {
    use std::time::Instant;

    use winit::{
        application::ApplicationHandler,
        event::{StartCause, WindowEvent},
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
        window::WindowId,
    };

    use super::{LOOK, NativeHotkeys};
    use crate::{DesktopError, hotkeys::Action};

    struct Waiting<R, F, G> {
        /// Taken once the loop runs.
        begin: Option<(R, F)>,
        go_on: G,
        registered: Option<NativeHotkeys>,
        result: Result<(), DesktopError>,
    }

    impl<R, F, G> ApplicationHandler for Waiting<R, F, G>
    where
        R: FnOnce() -> Result<NativeHotkeys, DesktopError>,
        F: FnOnce(Vec<Action>),
        G: Fn() -> bool,
    {
        fn new_events(&mut self, active: &ActiveEventLoop, _: StartCause) {
            if let Some((register, ready)) = self.begin.take() {
                match register() {
                    Ok(registered) => {
                        let missing = registered.missing.clone();
                        self.registered = Some(registered);
                        ready(missing);
                    }
                    Err(error) => self.result = Err(error),
                }
            }
            if self.registered.is_none() || !(self.go_on)() {
                active.exit();
            }
            active.set_control_flow(ControlFlow::WaitUntil(Instant::now() + LOOK));
        }

        fn resumed(&mut self, _: &ActiveEventLoop) {}

        fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
    }

    pub(super) fn run(
        register: impl FnOnce() -> Result<NativeHotkeys, DesktopError>,
        ready: impl FnOnce(Vec<Action>),
        go_on: impl Fn() -> bool,
    ) -> Result<(), DesktopError> {
        let failed = |error: winit::error::EventLoopError| DesktopError::Hotkeys(error.to_string());
        let mut builder = EventLoop::builder();
        // No icon in the Dock, and it never takes the focus.
        #[cfg(target_os = "macos")]
        {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder.with_activation_policy(ActivationPolicy::Accessory);
            builder.with_activate_ignoring_other_apps(false);
        }
        let events = builder.build().map_err(failed)?;
        let mut waiting = Waiting {
            begin: Some((register, ready)),
            go_on,
            registered: None,
            result: Ok(()),
        };
        events.run_app(&mut waiting).map_err(failed)?;
        waiting.result
    }
}

/// global-hotkey accepts one handler for the whole process, so it looks here.
static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

struct Active {
    ids: Vec<(u32, Action)>,
    pressed: Box<dyn Fn(Action) + Send>,
}

impl NativeHotkeys {
    /// Registers the Human's own hotkeys, or none if one is not available. The
    /// second set gets what is free. `pressed` is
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
        let mut missing = Vec::new();
        for (action, combo) in &hotkeys.also {
            match convert(combo) {
                Ok(hotkey) if manager.register(hotkey).is_ok() => {
                    ids.push((hotkey.id(), *action));
                }
                _ => missing.push(*action),
            }
        }
        *ACTIVE.lock().unwrap_or_else(PoisonError::into_inner) = Some(Active {
            ids,
            pressed: Box::new(pressed),
        });
        GlobalHotKeyEvent::set_event_handler(Some(on_event));
        Ok(Self {
            missing,
            _manager: manager,
        })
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
