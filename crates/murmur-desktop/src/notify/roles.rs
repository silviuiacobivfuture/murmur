//! Tells the Human when another machine serves the page, when a device signed in there,
//! and when nobody leads a room any more.
//!
//! Where the page is and who signed in goes by `Status::roles`, which says the same in
//! every room, though not at the same moment.

use std::{
    collections::{HashMap, HashSet},
    time::{SystemTime, UNIX_EPOCH},
};

use murmur_core::Label;
use murmur_proto::{
    Author, Change, ChangeInfo, EntryId, Leading, NewsKind, PhoneId, SignIn, Status,
};

use super::{Notice, Notifier, Titles, notice::MAX_PREVIEW};
use crate::text::one_line;

/// What is older when murmur starts was told before. It is still in the Inbox.
const SIGNED_IN_BEFORE: u64 = 60 * 60 * 1000;

#[derive(Default)]
pub(super) struct Told {
    /// Who serves the page, as each room said last.
    known: HashMap<String, Label>,
    /// What the Human knows.
    told: Option<Label>,
    /// Devices of which the Human heard. Each has an ID of its own, also later.
    signed_in: HashSet<PhoneId>,
    /// By room, since when nobody leads it. Told once.
    away: HashMap<String, u64>,
    /// By room, what was typed in a Claude and told.
    typed: HashMap<String, HashSet<EntryId>>,
}

impl Told {
    /// Returns a title and text if there is something new.
    fn note(&mut self, room: &str, status: &Status) -> Option<(String, String)> {
        // While the page is off or on its way, there is nothing to say.
        let on = status.roles.page.as_ref()?.machine.clone()?;
        let before = self.known.insert(room.to_owned(), on.clone());
        if before.as_ref() == Some(&on) || self.told.as_ref() == Some(&on) {
            return None;
        }
        // Nothing is unusual when murmur starts.
        let was = self.told.replace(on.clone())?;
        Some((
            format!("{on} serves the page now"),
            format!("It was {was} before. Open pages go there by themselves."),
        ))
    }

    /// Devices that signed in on the page and were not told yet.
    fn note_sign_ins(&mut self, status: &Status) -> Vec<(String, String)> {
        let new = status.roles.page.iter().flat_map(|page| &page.new);
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| u64::try_from(now.as_millis()).unwrap_or(u64::MAX));
        new.filter(|one| self.signed_in.insert(one.device))
            .filter(|one| now.saturating_sub(one.at) < SIGNED_IN_BEFORE)
            .map(|one| {
                let SignIn {
                    name,
                    from,
                    machine,
                    ..
                } = one;
                (
                    format!("{name} signed in on the page"),
                    format!(
                        "It came from {from}, at the address of {machine}. If that was not you, \
                         open murmur and say so."
                    ),
                )
            })
            .collect()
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
            removed,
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
        if *removed {
            return Some((
                "This room has no lead".into(),
                format!(
                    "You removed {agent}. Nobody gives out work here now. In murmur you can start \
                     a new lead or choose another agent."
                ),
            ));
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
    /// Learns from a room who leads and where the page is, and tells what is new. Call
    /// it whenever the status of that room changed, with `None` if this
    /// machine left it.
    pub fn set_roles(&mut self, room: &str, status: Option<&Status>) {
        let Some(status) = status else {
            self.roles.known.remove(room);
            self.roles.away.remove(room);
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
        let signed_in = self.roles.note_sign_ins(status);
        let typed = self.roles.note_typed(room, status);
        let all = [
            (NewsKind::Leaderless, leading.into_iter().collect()),
            (NewsKind::SignIn, signed_in),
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
