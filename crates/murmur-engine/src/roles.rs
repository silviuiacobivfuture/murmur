//! The main machine, the one where new leads start, and requests to move them. Also
//! whether the Human waits for the lead.
//!
//! This is what the log says. What follows from which machines can be reached
//! right now is up to the daemon (`main_role`, `takeover`).
//!
//! Entries are noted in whatever order they arrive, also an answer before its
//! request. Whether a machine is still in the room is looked at when somebody
//! asks, since that can change later.

mod choice;

use std::collections::BTreeMap;

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Role, RoleEnd};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Roles {
    main: Option<(Moment, MainChoice)>,
    lead_on: Option<(Moment, MachineId)>,
    requests: BTreeMap<EntryId, Known>,
    /// Requests that were closed by somebody who may do that.
    ended: BTreeMap<EntryId, Ended>,
    /// By the choice of lead that the Human waits for: when they last
    /// said so, and when that arrived here.
    waits: BTreeMap<EntryId, (Moment, u64)>,
}

/// What is known about a request. All of it can come before the request itself.
#[derive(Debug, Default)]
struct Known {
    asked: Option<Request>,
    /// What each machine said, on its page or not.
    answers: BTreeMap<(MachineId, bool), bool>,
    /// What each machine said about its end, and when that arrived here.
    closed_by: BTreeMap<(MachineId, bool), (RoleEnd, u64)>,
}

/// A request that is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    pub id: EntryId,
    pub role: Role,
    pub to: MachineId,
    pub how: RoleEnd,
    /// When that arrived here.
    pub at: u64,
}

#[derive(Debug, Clone, Copy)]
struct Request {
    at: Moment,
    role: Role,
    holder: MachineId,
    to: MachineId,
    since: u64,
}

/// Which machine this Human chose to serve the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MainChoice {
    pub page: bool,
    /// It stays named here when it leaves the room, since the Human has to
    /// choose another one then. See `Engine::is_member`.
    pub main: MachineId,
    /// Who stands in. Machines that left the room are not in it.
    pub order: Vec<MachineId>,
}

/// A request to move a role that has not ended, as far as the log says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub id: EntryId,
    pub role: Role,
    /// Who has the role according to the one who asked, which may be wrong.
    pub holder: MachineId,
    pub to: MachineId,
    /// When it was signed, by the clock of the machine that asked.
    pub at: u64,
    /// When this machine first had it, for its own clock.
    pub since: u64,
    /// Answers by the holder and by the receiver, each for its own side.
    pub by_holder: Option<bool>,
    pub by_receiver: Option<bool>,
    /// Answers given on a page, with the machine that signed each. Whether that
    /// one served the page is for the daemon to say.
    pub by_page: Vec<(MachineId, bool)>,
    /// Whom the role was given to after this was asked: the receiver if it was
    /// accepted, and otherwise the request is overtaken.
    pub moved: Option<MachineId>,
}

impl Known {
    /// How it ended, if somebody closed it who may do that.
    fn end(&self, id: EntryId) -> Option<Ended> {
        let asked = self.asked.as_ref()?;
        let (_, author, _) = asked.at;
        let mut closed = self.closed_by.iter();
        let counts = |by, withdraws| by == asked.holder || withdraws && by == author;
        let (_, &(how, at)) = closed.find(|&(&(by, withdraws), _)| counts(by, withdraws))?;
        Some(Ended {
            id,
            role: asked.role,
            to: asked.to,
            how,
            at,
        })
    }
}

impl Roles {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    ///
    /// - `Main`, `LeadPlace`: the latest `at` wins. The latter belongs to
    ///   the owner of the room, and so does whoever chooses it.
    /// - `RoleAnswered` without `page` counts only from the two machines named in
    ///   the request. If one of them says both, it refused: nothing may move that
    ///   the Human said no to.
    /// - `LeadWait` counts for the choice it names.
    /// - `RoleClosed` counts from the holder, and `Withdrawn` also from the
    ///   machine that asked.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        // A choice from the end of time could never be replaced.
        if !is_own || at.0.millis == u64::MAX {
            return;
        }
        let (_, author, sequence) = at;
        match event {
            Event::Main { page, main, order } => {
                let choice = MainChoice {
                    page: *page,
                    main: *main,
                    order: order.clone(),
                };
                latest(&mut self.main, at, choice);
            }
            Event::LeadPlace { machine } => latest(&mut self.lead_on, at, *machine),
            Event::RoleAsked { role, holder, to } => {
                let asked = Request {
                    at,
                    role: *role,
                    holder: *holder,
                    to: *to,
                    since: received,
                };
                let id = EntryId { author, sequence };
                self.about(id, |known| known.asked = Some(asked));
            }
            Event::RoleAnswered {
                request,
                allow,
                page,
            } => self.about(*request, |known| {
                let said = known.answers.entry((author, *page)).or_insert(*allow);
                *said &= *allow;
            }),
            Event::RoleClosed { request, how } => self.about(*request, |known| {
                let by = (author, *how == RoleEnd::Withdrawn);
                known.closed_by.entry(by).or_insert((*how, received));
            }),
            Event::LeadWait { chosen } => {
                let wait = (at, received);
                let held = self.waits.entry(*chosen).or_insert(wait);
                if held.0 < at {
                    *held = wait;
                }
            }
            _ => {}
        }
    }

    fn about(&mut self, id: EntryId, note: impl FnOnce(&mut Known)) {
        if self.ended.contains_key(&id) {
            return;
        }
        let known = self.requests.entry(id).or_default();
        note(known);
        if let Some(ended) = known.end(id) {
            self.requests.remove(&id);
            self.ended.insert(id, ended);
        }
    }
}

fn latest<T>(held: &mut Option<(Moment, T)>, at: Moment, new: T) {
    if held.as_ref().is_none_or(|(known, _)| *known < at) {
        *held = Some((at, new));
    }
}

impl Engine {
    /// Records a request. The daemon has checked that all three machines can be
    /// reached. Fails if both machines are the same or not this Human's.
    pub fn ask_role(
        &mut self,
        role: Role,
        holder: MachineId,
        to: MachineId,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        if role == Role::Lead {
            self.require_owner()?;
        }
        self.require_own_member(holder)?;
        let name = self.require_own_member(to)?;
        if holder == to {
            return Err(EngineError::RoleHeld(name));
        }
        // Signed later than what it is to replace, or it would seem to be done.
        let present = self.last_chosen(role);
        self.record_over(present, Event::RoleAsked { role, holder, to }, now)
    }

    /// Requests that were not closed, oldest first. One that names a machine
    /// that left, or was made by one, has ended without a word.
    pub fn roles_asked(&self) -> Vec<Asked> {
        let mut open: Vec<_> = self
            .roles
            .requests
            .iter()
            .filter_map(|(id, known)| Some((known.asked?, *id, known)))
            .filter(|(asked, id, _)| {
                let mut machines = [id.author, asked.holder, asked.to].into_iter();
                machines.all(|machine| self.is_own_member(machine))
                    && asked.holder != asked.to
                    && (asked.role == Role::Main || self.is_owners())
            })
            .collect();
        open.sort_by_key(|(asked, ..)| asked.at);
        open.into_iter()
            .map(|(asked, id, known)| {
                let side = |machine| known.answers.get(&(machine, false)).copied();
                let on_pages = known.answers.iter().filter(|((by, is_page), _)| {
                    // One that was removed for being stolen has no say.
                    *is_page && self.is_own_member(*by)
                });
                Asked {
                    id,
                    role: asked.role,
                    holder: asked.holder,
                    to: asked.to,
                    at: asked.at.0.millis,
                    since: asked.since,
                    by_holder: side(asked.holder),
                    by_receiver: side(asked.to),
                    by_page: on_pages.map(|((by, _), allow)| (*by, *allow)).collect(),
                    moved: self.moved_after(asked),
                }
            })
            .collect()
    }

    /// Requests that somebody closed.
    pub fn roles_ended(&self) -> Vec<Ended> {
        self.roles.ended.values().copied().collect()
    }

    /// Whom a role was given to after `asked`.
    fn moved_after(&self, asked: Request) -> Option<MachineId> {
        let choice = match asked.role {
            Role::Main => self.roles.main.as_ref().map(|(at, new)| (*at, new.main)),
            Role::Lead => self.roles.lead_on,
        };
        // Another order of those who stand in moves nothing.
        choice
            .filter(|(at, new)| *at > asked.at && *new != asked.holder)
            .map(|(_, new)| new)
    }

    fn role_asked(&self, request: EntryId) -> Result<Asked, EngineError> {
        let mut open = self.roles_asked().into_iter();
        open.find(|asked| asked.id == request)
            .ok_or(EngineError::RequestEnded)
    }

    /// Records an answer of the Human. `page` only if it came through the page
    /// of this machine. Without it, this must be one of the two machines. Saying
    /// the same again does nothing, and a refusal stays one.
    pub fn answer_role(
        &mut self,
        request: EntryId,
        allow: bool,
        page: bool,
        now: u64,
    ) -> Result<(), EngineError> {
        let asked = self.role_asked(request)?;
        let own = self.id();
        if !page && own != asked.holder && own != asked.to {
            return Err(EngineError::NotInRequest);
        }
        let known = self.roles.requests.get(&request);
        let said = known.and_then(|known| known.answers.get(&(own, page)));
        if said.is_some_and(|said| *said == allow || !said) {
            return Ok(());
        }
        let event = Event::RoleAnswered {
            request,
            allow,
            page,
        };
        self.record(event, now)?;
        Ok(())
    }

    /// Ends a request. Only the holder can do that, and with `Withdrawn` also
    /// the machine that asked.
    pub fn close_role(
        &mut self,
        request: EntryId,
        how: RoleEnd,
        now: u64,
    ) -> Result<(), EngineError> {
        let asked = self.role_asked(request)?;
        let own = self.id();
        let may_end = own == asked.holder || own == request.author && how == RoleEnd::Withdrawn;
        if !may_end {
            return Err(EngineError::NotInRequest);
        }
        self.record(Event::RoleClosed { request, how }, now)?;
        Ok(())
    }

    /// When the Human wanted to wait for the lead of `chosen`.
    pub(crate) fn wait_for(&self, chosen: EntryId) -> Option<(Timestamp, u64)> {
        let ((at, ..), received) = self.roles.waits.get(&chosen)?;
        Some((*at, *received))
    }

    /// Whether a machine is in the room and belongs to this Human.
    pub fn is_own_member(&self, machine: MachineId) -> bool {
        self.members.contains(machine) && self.is_same_human(machine)
    }

    /// The name of such a machine.
    pub(crate) fn require_own_member(&self, machine: MachineId) -> Result<Label, EngineError> {
        self.require_same_human(machine)?;
        let name = self.members.name(machine).ok_or(EngineError::Internal)?;
        if self.members.contains(machine) {
            Ok(name)
        } else {
            Err(EngineError::UnknownMachine(name))
        }
    }
}
