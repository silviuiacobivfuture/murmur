//! System notifications on macOS and Windows.

use std::thread;

use murmur_core::Popups;
use notify_rust::{Notification, NotificationResponse};

use super::{Decide, Decision, Notice, OpenWindow, Subject, SystemChannel};
use crate::DesktopError;

pub(super) struct System {
    decide: Decide,
    window: Option<OpenWindow>,
}

impl System {
    pub fn new(decide: Decide, window: Option<OpenWindow>) -> Self {
        Self { decide, window }
    }
}

impl SystemChannel for System {
    fn send(&mut self, notice: &Notice, popups: Popups) -> Result<(), DesktopError> {
        let mut notification = Notification::new();
        notification.summary(&notice.title).body(&notice.body);
        // Only for what waits for the Human, since each one needs a thread.
        if !notice.asks {
            return notification
                .show()
                .map(|_| ())
                .map_err(|error| DesktopError::Notifications(error.to_string()));
        }
        let subject = notice.approval.filter(|_| popups == Popups::Buttons);
        if let Some(subject) = subject {
            let (yes, no) = subject.labels();
            notification.action("allow", yes).action("deny", no);
        }
        let (decide, window) = (self.decide.clone(), self.window.clone());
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
                        NotificationResponse::Default => {
                            if let Some(window) = &window {
                                window();
                            }
                            return;
                        }
                        _ => return,
                    };
                    if let Some(subject) = subject {
                        decide(Decision { subject, allow });
                    }
                });
            })
            .map(|_| ())
            .map_err(|error| DesktopError::Notifications(error.to_string()))
    }

    /// Neither system lets a waiting notification be withdrawn through
    /// notify-rust. A late answer is harmless: the first one wins.
    fn close(&mut self, _subject: Subject) {}

    fn check(&mut self) -> Result<(), DesktopError> {
        Ok(())
    }

    /// Both systems hold notifications back themselves while paused.
    fn is_paused(&mut self) -> bool {
        false
    }
}
