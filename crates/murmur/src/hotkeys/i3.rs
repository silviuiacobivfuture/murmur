//! Hotkeys in i3's config.

use std::process::Command as Process;

use murmur_cli::{Env, Tone};
use murmur_desktop::{
    DesktopError,
    hotkeys::Hotkeys,
    i3::{self, Changes, Folders, Plan, Setup},
};
use murmur_proto::Failure;

use crate::failure;

pub(super) fn plan(hotkeys: &Hotkeys) -> Result<Plan, Failure> {
    let folders = Folders::current().ok_or_else(|| failure(&DesktopError::NoI3Config))?;
    let config = folders.i3_config().map_err(|error| failure(&error))?;
    let setup = Setup {
        hotkeys: hotkeys.clone(),
        program: std::env::current_exe().unwrap_or_else(|_| "murmur".into()),
        // The service has no display, so i3 starts the part that needs one.
        autostart: Some("desktop".into()),
    };
    i3::plan(&config, &folders, &setup).map_err(|error| failure(&error))
}

pub(super) fn are_installed() -> bool {
    plan(&Hotkeys::default()).is_ok_and(|plan| plan.file.exists())
}

/// Whether the i3 that runs uses them. `None` if it does not say.
pub(super) fn are_loaded() -> Option<bool> {
    let config = Folders::current()?.i3_config().ok()?;
    let asked = Process::new("i3-msg")
        .args(["-r", "-t", "get_config"])
        .output();
    let answer = asked.ok().filter(|output| output.status.success())?;
    i3::is_loaded(&config, &answer.stdout)
}

pub(super) fn apply(hotkeys: &Hotkeys) -> Result<(), Failure> {
    let changes = i3::apply(&plan(hotkeys)?).map_err(|error| failure(&error))?;
    report(&changes);
    reload(&changes);
    Ok(())
}

pub(super) fn take_out() -> Result<(), Failure> {
    let folders = Folders::current().ok_or_else(|| failure(&DesktopError::NoI3Config))?;
    let config = folders.i3_config().map_err(|error| failure(&error))?;
    let changes = i3::remove(&config).map_err(|error| failure(&error))?;
    report(&changes);
    reload(&changes);
    Ok(())
}

pub(super) fn report(changes: &Changes) {
    let look = Env::real().look();
    let done = look.paint(Tone::Good, "✓");
    if changes.changed.is_empty() {
        println!("{done} Nothing had to change.");
    }
    for file in &changes.changed {
        println!("{done} Changed {}", file.display());
    }
    for file in &changes.backups {
        let line = format!("  The old version is in {}", file.display());
        println!("{}", look.paint(Tone::Quiet, &line));
    }
}

fn reload(changes: &Changes) {
    if changes.changed.is_empty() {
        return;
    }
    let done = Env::real().look().paint(Tone::Good, "✓");
    let reloaded = Process::new("i3-msg").args(["-q", "reload"]).status();
    if reloaded.is_ok_and(|status| status.success()) {
        println!("{done} i3 has reloaded its config, so the change works now.");
    } else {
        println!("Reload i3 to use the change: i3-msg reload");
    }
}
