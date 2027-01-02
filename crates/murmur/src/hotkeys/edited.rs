//! Whether the Human changed by hand what murmur wrote for the keys. Then an update leaves it.

use murmur_desktop::{
    DesktopError,
    hotkeys::{Action, Combo, Place, cosmic, gnome},
    i3::{self, Folders},
};
use murmur_proto::Failure;
use serde_json::Value;

use super::config_folder;
use crate::{
    failure,
    settings::{self, Settings},
};

/// Where the changed keys are, for people. `None` if they are as murmur wrote them.
pub(super) fn by_hand(place: Place) -> Result<Option<String>, Failure> {
    let mut sets = Settings::read()?.hotkeys.written(&second());
    if !knew_add() {
        sets[0].retain(|(action, _)| *action != Action::AddFiles);
    }
    let failed = |error: DesktopError| failure(&error);
    let (is_edited, file) = match place {
        Place::I3 => {
            let folders = Folders::current().ok_or_else(|| failed(DesktopError::NoI3Config))?;
            let config = folders.i3_config().map_err(failed)?;
            let edited = i3::is_edited(&config, &sets).map_err(failed)?;
            (edited, "murmur.conf of i3".to_owned())
        }
        Place::Gnome => {
            let edited = gnome::is_edited(&gnome::gsettings, &sets).map_err(failed)?;
            (edited, "the settings of GNOME".into())
        }
        Place::Cosmic => {
            let edited = cosmic::is_edited(&config_folder(), &sets).map_err(failed)?;
            (edited, "the settings of COSMIC".into())
        }
        // murmur asks the system for these itself, so they are only in its own settings.
        Place::Portal | Place::System | Place::Nowhere => return Ok(None),
    };
    Ok(is_edited.then_some(file))
}

fn stored() -> Value {
    let json = std::fs::read(settings::path()).unwrap_or_default();
    serde_json::from_slice(&json).unwrap_or_default()
}

/// The second set that 0.8 kept beside the first one. This version does not read it else.
pub(super) fn second() -> Vec<(Action, Combo)> {
    let stored = stored();
    serde_json::from_value(stored["hotkeys"]["also"].clone()).unwrap_or_default()
}

/// Versions before 0.5 had three keys.
fn knew_add() -> bool {
    !stored()["hotkeys"]["add_files"].is_null()
}
