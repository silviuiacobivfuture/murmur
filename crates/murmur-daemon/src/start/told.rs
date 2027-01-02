//! Whether the Human knows all that the yes for starts on this machine does. Before, it only
//! let the Human start agents. Now murmur also starts a lead there by itself. Who said yes
//! before that reads it once. A new yes shows it before the PIN.

use std::sync::atomic::Ordering;

use murmur_engine::Engine;
use murmur_proto::Area;

use super::State;
use crate::{
    DaemonError,
    house::House,
    human,
    profile::{Profile, STARTS_TOLD},
};

impl State {
    /// Without the file the Human is told, once more at worst.
    pub(crate) fn load(&self, profile: &Profile) {
        let told = profile.load(STARTS_TOLD).ok().flatten().unwrap_or(false);
        self.told.store(told, Ordering::Relaxed);
    }

    /// Whether it is time to tell it. Without a yes that counts, nothing starts.
    pub(crate) fn is_untold(&self, engine: &Engine) -> bool {
        !self.told.load(Ordering::Relaxed)
            && !crate::hub::is_removed(engine)
            && human::is_open(engine, Area::Starts).unwrap_or(false)
    }
}

pub(super) fn keep(house: &House) -> Result<(), DaemonError> {
    let starts = &house.first().hub.fleet.starts;
    if !starts.told.load(Ordering::Relaxed) {
        house.profile()?.save(STARTS_TOLD, &true)?;
        starts.told.store(true, Ordering::Relaxed);
        for room in house.rooms() {
            room.hub.changed();
        }
    }
    Ok(())
}
