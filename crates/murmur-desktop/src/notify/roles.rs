//! Tells the Human when another machine serves the page, since the address in
//! their phone may then be the wrong one, when nobody leads a room any more,
//! and when a role would move.
//!
//! Where the page is goes by `Status::roles`, which says the same in every
//! room, though not at the same moment.

use std::collections::{HashMap, HashSet};

use murmur_core::Label;
use murmur_proto::{
    Author, Change, ChangeInfo, EntryId, Holding, Leading, NewsKind, Role, RoleRequest, Status,
};

use super::{Notice, Notifier, Titles, notice::MAX_PREVIEW};
use crate::text::one_line;

/// The machine that serves the page, and the main machine.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Page {
    on: Label,
    main: Label,
}

#[derive(Default)]
pub(super) struct Told {
    /// As each room said last.
    known: HashMap<String, Page>,
    /// What the Human knows.
    told: Option<Page>,
    /// By room, since when nobody leads it. Told once.
    away: HashMap<String, u64>,
    /// By room, the requests that were told. One is open for 10 minutes.
    requests: HashMap<String, HashSet<EntryId>>,
    /// By room, what was typed in a Claude and told.
    typed: HashMap<String, HashSet<EntryId>>,
}

impl Told {
    /// Returns a title and text if there is something new.
    fn note(&mut self, room: &str, status: &Status) -> Option<(String, String)> {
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
        let before = self.known.insert(room.to_owned(), page.clone());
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
    /// A lead that is away. While the Human waits for it on purpose, or
    /// starts another one, they know.
    fn note_leading(&mut self, room: &str, status: &Status) -> Option<(String, String)> {
        let Leading::Away {
            agent,
            since,
            restartable,
            ..
        } = &status.roles.leading
        else {
            if status.roles.leading == Leading::Here {
                self.away.remove(room);
            }
            return None;
        };
        if self.away.insert(room.to_owned(), *since) == Some(*since) {
            return None;
        }
        let how = match restartable {
            true => "start it again, choose another one, or wait",
            false => "choose another one, start a new one, or wait",
        };
        Some((
            format!("The lead {agent} is away"),
            format!("Nobody leads the other agents now. In murmur you can {how}."),
        ))
    }

    /// Requests to move a role that were not told yet. The Human answers in
    /// murmur, where they see what it means, so there are no buttons.
    fn note_requests(&mut self, room: &str, status: &Status) -> Vec<(String, String)> {
        let is_open = |request: &&RoleRequest| {
            let RoleRequest {
                holder_accepted,
                receiver_accepted,
                ..
            } = request;
            !(*holder_accepted && *receiver_accepted)
        };
        let known = self.requests.entry(room.to_owned()).or_default();
        known.retain(|id| status.role_requests.iter().any(|open| open.id == *id));
        let open = status.role_requests.iter().filter(is_open);
        open.filter(|request| known.insert(request.id))
            .map(|request| {
                let RoleRequest {
                    from, holder, to, ..
                } = request;
                (
                    match request.role {
                        Role::Main => format!("Make {to} the main machine?"),
                        Role::Lead => format!("Start new leads on {to}?"),
                    },
                    format!(
                        "Asked for on {from}. It would move there from {holder}. Nothing moves \
                         until you accept it in murmur."
                    ),
                )
            })
            .collect()
    }

    /// Commands that somebody typed in a Claude. The Human allows them in murmur, where
    /// all of the text is.
    fn note_typed(&mut self, room: &str, status: &Status) -> Vec<(String, String)> {
        let known = self.typed.entry(room.to_owned()).or_default();
        known.retain(|id| status.changes.iter().any(|open| open.id == *id));
        let words = |info: &ChangeInfo| match &info.change {
            Some(Change::Typed { command, .. }) => Some(command.clone()),
            _ => None,
        };
        let typed = status.changes.iter();
        let typed = typed.filter_map(|info| Some((info, words(info)?)));
        typed
            .filter(|(info, _)| known.insert(info.id))
            .map(|(info, command)| {
                let place = match &info.by {
                    Author::Agent(agent) => format!("{agent}@{}", info.machine),
                    _ => format!("a Claude on {}", info.machine),
                };
                (
                    format!("Typed in {place}. Allow it?"),
                    one_line(&command, MAX_PREVIEW),
                )
            })
            .collect()
    }
}

impl Notifier {
    /// Learns from a room who has which role, and tells what is new. Call
    /// it whenever the status of that room changed, with `None` if this
    /// machine left it.
    pub fn set_roles(&mut self, room: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.roles.known.remove(room);
            self.roles.away.remove(room);
            self.roles.requests.remove(room);
            self.roles.typed.remove(room);
            return;
        };
        self.hidden.clone_from(&status.hidden);
        if let Some((title, body)) = self.roles.note(room, status) {
            self.popups = status.popups;
            // It falls back by itself; what is left is for `murmur doctor`.
            let _ = self.fall_back(&Notice {
                news: Some(NewsKind::PageMoved),
                title,
                body: one_line(&body, MAX_PREVIEW),
                approval: None,
                asks: false,
            });
        }
        let leading = self.roles.note_leading(room, status);
        let requests = self.roles.note_requests(room, status);
        let typed = self.roles.note_typed(room, status);
        let all = [
            (NewsKind::Leaderless, leading.into_iter().collect()),
            (NewsKind::Role, requests),
            (NewsKind::Change, typed),
        ];
        let all = all.into_iter().flat_map(|(news, told): (_, Vec<_>)| {
            told.into_iter()
                .map(move |(title, body)| (news, title, body))
        });
        for (news, title, body) in all {
            self.popups = status.popups;
            let notice = Notice {
                news: Some(news),
                title,
                body,
                approval: None,
                asks: false,
            };
            // Unlike the page, this is about one room.
            let _ = self.fall_back(&Titles::new(status).place(notice));
        }
    }
}
