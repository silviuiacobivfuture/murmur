//! Sets the hotkeys up and takes them out again, on each desktop in its way.

use std::time::Duration;

use murmur_cli::{Env, Tone, exit};
use murmur_desktop::{
    DesktopError,
    hotkeys::{Hotkeys, Place, cosmic, gnome},
};
use murmur_proto::Failure;

use super::{
    are_installed, config_folder, i3, installed_at, listener, listener::State, place, taken,
};
use crate::{Outcome, failure, settings::Settings};

/// How long the desktop part may take to use new hotkeys.
const PATIENCE: Duration = Duration::from_secs(8);
/// The same if the Human has to agree in a dialog of their desktop.
const DIALOG: Duration = Duration::from_secs(60);

fn save(hotkeys: &Hotkeys, listen: bool) -> Result<(), Failure> {
    let mut settings = Settings::read()?;
    settings.hotkeys = hotkeys.clone();
    settings.listen = listen;
    settings.save()
}

/// Sets them up on this desktop and keeps them as this machine's setting.
pub fn apply(hotkeys: &Hotkeys) -> Result<(), Failure> {
    hotkeys.validate().map_err(|error| failure(&error))?;
    let place = place();
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    let done = Env::real().look().paint(Tone::Good, "✓");
    match place {
        Place::I3 => i3::apply(hotkeys)?,
        Place::Gnome => {
            let set = gnome::install(&gnome::gsettings, hotkeys, &program);
            set.map_err(|error| failure(&error))?;
            println!("{done} They work now. You also find them in Settings, under Keyboard.");
        }
        Place::Cosmic => {
            let changes = cosmic::install(&config_folder(), hotkeys, &program);
            i3::report(&changes.map_err(|error| failure(&error))?);
            println!("{done} They work now. You also find them in Settings, under Keyboard.");
        }
        Place::Portal | Place::System => return listen(place, hotkeys),
        Place::Nowhere => {
            let why = "neither DISPLAY nor WAYLAND_DISPLAY is set".into();
            return Err(failure(&DesktopError::NoDisplay(why)));
        }
    }
    save(hotkeys, false)
}

/// Has the desktop part use them, and waits for what comes of it.
fn listen(place: Place, hotkeys: &Hotkeys) -> Result<(), Failure> {
    State::forget();
    save(hotkeys, true)?;
    let patience = if place == Place::Portal {
        println!("Your desktop may ask you now whether murmur may use these keys. Allow them.");
        DIALOG
    } else {
        PATIENCE
    };
    let done = Env::real().look().paint(Tone::Good, "✓");
    match listener::wait(patience) {
        Some(State {
            failure: Some(failure),
            ..
        }) => Err(failure),
        Some(_) => {
            println!("{done} They work now, whenever murmur's background service runs.");
            Ok(())
        }
        None => {
            println!(
                "{done} Saved. They work once murmur's background service runs in this desktop \
                 session: `murmur service start`."
            );
            Ok(())
        }
    }
}

/// After an update, which may know more hotkeys than those that were set up.
/// Whatever cannot be done stays as it was, without a word.
pub(super) fn refresh() -> Outcome {
    let place = place();
    let hotkeys = Settings::read()?.hotkeys;
    let is_needed = !place.needs_listener() && installed_at(place);
    if is_needed && taken(place, &hotkeys).is_ok_and(|taken| taken.is_none()) {
        apply(&hotkeys)?;
    }
    Ok(exit::OK)
}

/// Takes out what murmur set up, on whichever desktop that was.
pub fn take_out() -> Result<(), Failure> {
    let done = Env::real().look().paint(Tone::Good, "✓");
    let mut any = false;
    if i3::are_installed() {
        i3::take_out()?;
        any = true;
    }
    if cosmic::are_installed(&config_folder()) {
        let changes = cosmic::remove(&config_folder());
        i3::report(&changes.map_err(|error| failure(&error))?);
        any = true;
    }
    // Asking elsewhere could start its settings service for nothing.
    if place() == Place::Gnome {
        let run = &gnome::gsettings;
        any |= gnome::remove(run).map_err(|error| failure(&error))?;
    }
    let mut settings = Settings::read()?;
    if settings.listen {
        settings.listen = false;
        settings.save()?;
        State::forget();
        any = true;
    }
    #[cfg(target_os = "linux")]
    super::entry::remove();
    println!(
        "{done} {}",
        if any {
            "murmur's hotkeys are gone."
        } else {
            "There were none."
        }
    );
    Ok(())
}

/// Whether `take_out` would find any.
pub fn any_installed() -> bool {
    i3::are_installed() || cosmic::are_installed(&config_folder()) || are_installed()
}
