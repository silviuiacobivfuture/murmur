//! Plays a sound of murmur with what the system has, and tells when somebody used this
//! computer last.

mod player;
mod used;

use std::path::PathBuf;

use murmur_core::Sound;
use murmur_proto::Failure;

use self::player::{Player, System};
pub use self::used::used;

/// Where this is set, murmur makes no sound on the computer at all. Tests of the whole
/// program set it.
pub const SILENT: &str = "MURMUR_SILENT";

fn player() -> Result<Player, Failure> {
    if std::env::var_os(SILENT).is_some_and(|value| !value.is_empty()) {
        return Err(silent());
    }
    let folders = std::env::var_os("PATH").unwrap_or_default();
    let folders: Vec<PathBuf> = std::env::split_paths(&folders).collect();
    Player::find(System::here(), &folders)
}

fn silent() -> Failure {
    Failure {
        code: "sound.off".into(),
        message: "this computer makes no sound for murmur".into(),
        why: format!("{SILENT} is set in the environment of murmur"),
        fix: format!("remove {SILENT}, and start murmur again"),
    }
}

/// What plays the sounds here, or why nothing can now. Plays nothing.
pub fn check() -> Result<String, Failure> {
    let player = player()?;
    player.is_heard()?;
    Ok(player.name().into())
}

/// Plays it to its end. The volume goes from 0 to 100.
pub fn play(sound: Sound, volume: u8) -> Result<(), Failure> {
    player()?.play(&sound.wav(volume))
}
