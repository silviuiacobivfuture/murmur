//! Tells the screens, the other machines and the tasks of this daemon that something is new.

use murmur_proto::Activity;

use crate::{house::House, hub::Hub};

impl Hub {
    pub(crate) fn changed(&self) {
        self.changes.send_modify(|count| *count += 1);
        self.tell(Activity::StatusChanged);
        self.fleet.changes.send_modify(|count| *count += 1);
    }

    /// As `changed`, for whoever has the lock of the engine: this only wakes others.
    pub(crate) fn changed_inside(&self) {
        self.changes.send_modify(|count| *count += 1);
        let _ = self.activity.send(Activity::StatusChanged);
        self.fleet.changes.send_modify(|count| *count += 1);
    }

    pub(crate) fn tell(&self, activity: Activity) {
        if let Some(house) = self.fleet.house() {
            house.sounds.note(&activity);
        }
        // Fails only when nobody is listening.
        let _ = self.activity.send(activity);
    }
}

impl House {
    /// What this machine says about itself is different. The group of the Human's machines is
    /// no room, and hears of it as well.
    pub(crate) fn changed(&self) {
        for place in self.rooms().into_iter().chain(self.own.places()) {
            place.hub.changed();
        }
    }

    /// For what concerns the machine, whichever room a screen shows.
    pub(crate) fn tell_all(&self, activity: &Activity) {
        for room in self.rooms() {
            room.hub.tell(activity.clone());
        }
    }
}
