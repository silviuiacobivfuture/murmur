//! macOS. It asks the Human once whether murmur may press keys.

use std::{process::Command, thread, time::Duration};

use objc2_core_graphics::{
    CGEvent, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation,
    CGPreflightPostEventAccess, CGRequestPostEventAccess,
};

use super::{Act, Down, Focus, Key, RELEASE, Unpressed, front, keys, programs, wait_for_release};

/// Places on the keyboard, which are the same for most layouts.
const C: u16 = 8;
const V: u16 = 9;
const BETWEEN: Duration = Duration::from_millis(8);

fn ask(arguments: &[&str]) -> Result<String, Unpressed> {
    let output = Command::new("/usr/bin/lsappinfo").args(arguments).output();
    let output = output.map_err(|error| Unpressed::Failed(error.to_string()))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub(super) fn focus() -> Result<Focus, Unpressed> {
    let line = ask(&["front"])?;
    let id = front::number(&line).ok_or(Unpressed::NoFocus)?;
    let about = ask(&["info", "-only", "bundleid", "-only", "name", line.trim()])?;
    let bundle = front::value(&about, "CFBundleIdentifier").unwrap_or_default();
    let name = front::value(&about, "LSDisplayName").unwrap_or(bundle);
    Ok(Focus {
        id,
        kind: programs::kind([bundle, name]),
        program: crate::text::one_line(name, 40),
    })
}

pub(super) fn is_allowed() -> bool {
    CGPreflightPostEventAccess()
}

pub(super) fn press(wanted: &Focus, act: Act) -> Result<(), Unpressed> {
    if !is_allowed() {
        // Shows the question of the system, and puts murmur in its list.
        CGRequestPostEventAccess();
        return Err(Unpressed::NotAllowed);
    }
    wait_for_release(RELEASE, || Ok(down()))?;
    if focus()?.id != wanted.id {
        return Err(Unpressed::Moved);
    }
    for key in keys(act, wanted.kind) {
        let code = match key {
            Key::C => C,
            Key::V => V,
            // It is part of the event of the letter, so it cannot stay pressed.
            _ => continue,
        };
        for is_down in [true, false] {
            let event = CGEvent::new_keyboard_event(None, code, is_down);
            let event = event.ok_or_else(|| Unpressed::Failed("macOS made no event".into()))?;
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            thread::sleep(BETWEEN);
        }
    }
    Ok(())
}

fn down() -> Down {
    let state = CGEventSourceStateID::CombinedSessionState;
    let modifiers = CGEventFlags::MaskShift
        | CGEventFlags::MaskControl
        | CGEventFlags::MaskAlternate
        | CGEventFlags::MaskCommand;
    if CGEventSource::flags_state(state).intersects(modifiers) {
        return Down::Modifier;
    }
    match [C, V]
        .iter()
        .any(|key| CGEventSource::key_state(state, *key))
    {
        true => Down::Plain,
        false => Down::Nothing,
    }
}
