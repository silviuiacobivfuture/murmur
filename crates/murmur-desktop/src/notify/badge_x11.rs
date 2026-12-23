use murmur_core::Label;
use murmur_proto::Transfer;

use super::channel::{BadgeChannel, Missed, NoBadge};
use crate::badge::{Badge, BadgeError, BadgeEvent};

pub(super) fn platform_badge(display: Option<&str>) -> Box<dyn BadgeChannel> {
    match Badge::new(display) {
        Ok(badge) => Box::new(badge),
        Err(_) => Box::new(NoBadge),
    }
}

impl From<BadgeError> for Missed {
    fn from(error: BadgeError) -> Self {
        match error {
            BadgeError::Fullscreen => Self::new(
                "a window is fullscreen",
                "nothing to do; the badge returns when you leave fullscreen",
            ),
            BadgeError::Unavailable(error) => Self::from(&error),
        }
    }
}

impl BadgeChannel for Badge {
    fn moved(&mut self, transfer: &Transfer) -> Result<(), Missed> {
        Ok(self.show(BadgeEvent::Moved(transfer.clone()))?)
    }

    fn approval(&mut self, machine: &Label) -> Result<(), Missed> {
        Ok(self.show(BadgeEvent::ApprovalNeeded(machine.clone()))?)
    }

    fn hide(&mut self) {
        Badge::hide(self);
    }

    fn check(&mut self) -> Result<(), Missed> {
        Ok(Badge::check(self)?)
    }
}
