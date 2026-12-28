//! Tells the Human when another machine serves the page, since the address in
//! their phone may then be the wrong one.
//!
//! It goes by `Status::roles`, which says the same in every session, though not
//! at the same moment.

use std::collections::HashMap;

use murmur_core::Label;
use murmur_proto::{Holding, Status};

use super::Notifier;

/// The machine that serves the page, and the main machine.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Page {
    on: Label,
    main: Label,
}

#[derive(Default)]
pub(super) struct Told {
    /// As each session said last.
    known: HashMap<String, Page>,
    /// What the Human knows.
    told: Option<Page>,
}

impl Told {
    /// Returns a title and text if there is something new.
    fn note(&mut self, session: &str, status: &Status) -> Option<(String, String)> {
        // While the page is off or on its way, there is nothing to say.
        status.roles.page_url.as_ref()?;
        let main = status.roles.main.as_ref()?;
        let on = match main.state {
            Holding::Here => &main.machine,
            Holding::Replaced | Holding::Returning => main.standing_in.as_ref()?,
            Holding::Unknown | Holding::Missing | Holding::Moving => return None,
        };
        let page = Page {
            on: on.clone(),
            main: main.machine.clone(),
        };
        let before = self.known.insert(session.to_owned(), page.clone());
        if before.as_ref() == Some(&page) || self.told.as_ref() == Some(&page) {
            return None;
        }
        let told = self.told.replace(page);
        let machine = &main.machine;
        if on != machine {
            let why = match main.state {
                Holding::Returning => "is back and will ask for the page",
                _ => "cannot be reached",
            };
            return Some((
                format!("The page is on {on} now"),
                format!("Your main machine {machine} {why}. {on} stands in for it."),
            ));
        }
        // Nothing is unusual when murmur starts.
        Some(match told?.main == *machine {
            true => (
                format!("The page is on {machine} again"),
                "Your main machine is back.".into(),
            ),
            false => (
                format!("{machine} is your main machine now"),
                "The page is there. The old address leads to it.".into(),
            ),
        })
    }
}

impl Notifier {
    /// Learns from a session where the page is, and tells if that changed. Call
    /// it whenever the status of that session changed, with `None` if this
    /// machine left it.
    pub fn set_roles(&mut self, session: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.roles.known.remove(session);
            return;
        };
        if let Some((title, body)) = self.roles.note(session, status) {
            self.popups = status.popups;
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.tell(&title, &body);
        }
    }
}
