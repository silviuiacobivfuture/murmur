//! Tells the Human when another machine serves the page, since the address in
//! their phone may then be the wrong one, when nobody leads a session any more,
//! and when a role would move.
//!
//! Where the page is goes by `Status::roles`, which says the same in every
//! session, though not at the same moment.

use std::collections::{HashMap, HashSet};

use murmur_core::Label;
use murmur_proto::{EntryId, Holding, Leading, Role, RoleRequest, Status};

use super::{Notice, Notifier, Titles};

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
    /// By session, since when nobody leads it. Told once.
    away: HashMap<String, u64>,
    /// By session, the requests that were told. One is open for 10 minutes.
    requests: HashMap<String, HashSet<EntryId>>,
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

impl Told {
    /// An orchestrator that is away. While the Human waits for it on purpose, or
    /// starts another one, they know.
    fn note_leading(&mut self, session: &str, status: &Status) -> Option<(String, String)> {
        let Leading::Away {
            agent,
            since,
            restartable,
            ..
        } = &status.roles.leading
        else {
            if status.roles.leading == Leading::Here {
                self.away.remove(session);
            }
            return None;
        };
        if self.away.insert(session.to_owned(), *since) == Some(*since) {
            return None;
        }
        let how = match restartable {
            true => "start it again, choose another one, or wait",
            false => "choose another one, start a new one, or wait",
        };
        Some((
            format!("The orchestrator {agent} is away"),
            format!("Nobody leads the other agents now. In murmur you can {how}."),
        ))
    }

    /// Requests to move a role that were not told yet. The Human answers in
    /// murmur, where they see what it means, so there are no buttons.
    fn note_requests(&mut self, session: &str, status: &Status) -> Vec<(String, String)> {
        let is_open = |request: &&RoleRequest| {
            let RoleRequest {
                holder_accepted,
                receiver_accepted,
                ..
            } = request;
            !(*holder_accepted && *receiver_accepted)
        };
        let known = self.requests.entry(session.to_owned()).or_default();
        known.retain(|id| status.role_requests.iter().any(|open| open.id == *id));
        let open = status.role_requests.iter().filter(is_open);
        open.filter(|request| known.insert(request.id))
            .map(|request| {
                let RoleRequest {
                    from, holder, to, ..
                } = request;
                let what = match request.role {
                    Role::Main => "the main machine",
                    Role::Home => "the home of this session",
                };
                (
                    format!("Make {to} {what}?"),
                    format!(
                        "Asked for on {from}. It would move there from {holder}. Nothing moves \
                         until you accept it in murmur."
                    ),
                )
            })
            .collect()
    }
}

impl Notifier {
    /// Learns from a session who has which role, and tells what is new. Call
    /// it whenever the status of that session changed, with `None` if this
    /// machine left it.
    pub fn set_roles(&mut self, session: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.roles.known.remove(session);
            self.roles.away.remove(session);
            self.roles.requests.remove(session);
            return;
        };
        if let Some((title, body)) = self.roles.note(session, status) {
            self.popups = status.popups;
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.tell(&title, &body);
        }
        let leading = self.roles.note_leading(session, status);
        let requests = self.roles.note_requests(session, status);
        for (title, body) in leading.into_iter().chain(requests) {
            self.popups = status.popups;
            let notice = Notice {
                title,
                body,
                approval: None,
                asks: false,
            };
            // Unlike the page, this is about one session.
            let _ = self.fall_back(&Titles::new(status).place(notice));
        }
    }
}
