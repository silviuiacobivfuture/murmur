//! System notifications on macOS and Windows.

use std::thread;

use murmur_proto::EntryId;
use notify_rust::{Notification, NotificationResponse};

use super::{Decide, Decision, Notice, OpenWindow, SystemChannel};
use crate::DesktopError;

pub(super) struct System {
    decide: Decide,
}

impl System {
    /// These systems show buttons themselves, so the window is not needed.
    pub fn new(decide: Decide, _: Option<OpenWindow>) -> Self {
        Self { decide }
    }
}

impl SystemChannel for System {
    fn send(&mut self, notice: &Notice) -> Result<(), DesktopError> {
        let mut notification = Notification::new();
        notification.summary(&notice.title).body(&notice.body);
        let Some(message) = notice.approval else {
            return notification
                .show()
                .map(|_| ())
                .map_err(|error| DesktopError::Notifications(error.to_string()));
        };
        notification.action("allow", "Allow").action("deny", "Deny");
        let decide = self.decide.clone();
        // Both systems report the answer only to whoever waits for it.
        thread::Builder::new()
            .name("approval".into())
            .spawn(move || {
                let Ok(shown) = notification.show() else {
                    return;
                };
                let _ = shown.wait_for_response(|answer: &NotificationResponse| {
                    let allow = match answer {
                        NotificationResponse::Action(action) if action == "allow" => true,
                        NotificationResponse::Action(action) if action == "deny" => false,
                        _ => return,
                    };
                    decide(Decision { message, allow });
                });
            })
            .map(|_| ())
            .map_err(|error| DesktopError::Notifications(error.to_string()))
    }

    /// Neither system lets a waiting notification be withdrawn through
    /// notify-rust. A late answer is harmless: the first one wins.
    fn close(&mut self, _message: &EntryId) {}

    fn check(&mut self) -> Result<(), DesktopError> {
        Ok(())
    }

    /// Both systems hold notifications back themselves while paused.
    fn is_paused(&mut self) -> bool {
        false
    }
}
