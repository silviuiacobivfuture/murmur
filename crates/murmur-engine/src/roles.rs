//! The main machine, the home of the session, and requests to move them. Also
//! whether the Human waits for the orchestrator.
//!
//! This is what the log says. What follows from which machines can be reached
//! right now is up to the daemon (`main_role`, `takeover`).
//!
//! Entries are noted in whatever order they arrive, also an answer before its
//! request. Whether a machine is still in the session is looked at when somebody
//! asks, since that can change later.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{EntryId, Event, Role, RoleEnd};

use crate::{Engine, EngineError, members::Moment};

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Roles {
    main: Option<(Moment, MainChoice)>,
    home: Option<(Moment, MachineId)>,
    requests: BTreeMap<EntryId, Known>,
    /// Requests that were closed by somebody who may do that.
    ended: BTreeSet<EntryId>,
    /// By the choice of orchestrator that the Human waits for: when they last
    /// said so, and when that arrived here.
    waits: BTreeMap<EntryId, (Moment, u64)>,
}

/// What is known about a request. All of it can come before the request itself.
#[derive(Debug, Default)]
struct Known {
    asked: Option<Request>,
    /// What each machine said, on its page or not.
    answers: BTreeMap<(MachineId, bool), bool>,
    closed_by: BTreeSet<(MachineId, bool)>,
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
    /// It stays named here when it leaves the session, since the Human has to
    /// choose another one then. See `Engine::is_member`.
    pub main: MachineId,
    /// Who stands in. Machines that left the session are not in it.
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
    /// Whether somebody closed it who may do that.
    fn is_ended(&self) -> bool {
        self.asked.as_ref().is_some_and(|asked| {
            let (_, author, _) = asked.at;
            let mut closed = self.closed_by.iter();
            closed.any(|&(by, withdraws)| by == asked.holder || withdraws && by == author)
        })
    }
}

impl Roles {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    ///
    /// - `Main`, `SessionHome`: the latest `at` wins. A home machine belongs to
    ///   the owner of the session, and so does whoever chooses it.
    /// - `RoleAnswered` without `page` counts only from the two machines named in
    ///   the request. If one of them says both, it refused: nothing may move that
    ///   the Human said no to.
    /// - `OrchestratorWait` counts for the choice it names.
    /// - `RoleClosed` counts from the holder, and `Withdrawn` also from the
    ///   machine that asked.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, received: u64) {
        if !is_own {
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
            Event::SessionHome { machine } => latest(&mut self.home, at, *machine),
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
                known.closed_by.insert((author, *how == RoleEnd::Withdrawn));
            }),
            Event::OrchestratorWait { chosen } => {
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
        if self.ended.contains(&id) {
            return;
        }
        let known = self.requests.entry(id).or_default();
        note(known);
        if known.is_ended() {
            self.requests.remove(&id);
            self.ended.insert(id);
        }
    }
}

fn latest<T>(held: &mut Option<(Moment, T)>, at: Moment, new: T) {
    if held.as_ref().is_none_or(|(known, _)| *known < at) {
        *held = Some((at, new));
    }
}

impl Engine {
    /// `None` until the Human chose. Then the daemon has a rule for who it is.
    pub fn main_choice(&self) -> Option<MainChoice> {
        let (_, choice) = self.roles.main.as_ref()?;
        // The machines of other Humans have a role only among their own.
        self.is_same_human(choice.main).then(|| MainChoice {
            order: self.stand_ins(choice),
            ..*choice
        })
    }

    /// The entry of the latest choice, by which machines tell whether they act on
    /// the same one.
    pub fn main_chosen(&self) -> Option<EntryId> {
        self.main_choice()?;
        let ((_, author, sequence), _) = self.roles.main.as_ref()?;
        Some(EntryId {
            author: *author,
            sequence: *sequence,
        })
    }

    /// The order of a choice, without the main machine and those that left.
    fn stand_ins(&self, choice: &MainChoice) -> Vec<MachineId> {
        let mut seen = BTreeSet::from([choice.main]);
        let order = choice.order.iter().copied();
        order
            .filter(|machine| self.is_own_member(*machine) && seen.insert(*machine))
            .collect()
    }

    /// Replaces the choice, signed later than the one before. Fails if the main
    /// machine is not one of this Human's.
    pub fn choose_main(&mut self, choice: MainChoice, now: u64) -> Result<(), EngineError> {
        self.require_own_member(choice.main)?;
        let order = self.stand_ins(&choice);
        let choice = MainChoice { order, ..choice };
        let before = self.roles.main.as_ref().map(|((at, ..), _)| *at);
        let asked = self.last_asked(Role::Main);
        // It stays in the log for good, so the same is not said twice, unless it
        // answers a request: who stood in gives the role back to the one chosen.
        if self.main_choice().as_ref() == Some(&choice) && asked <= before {
            return Ok(());
        }
        let replaced = before.max(asked);
        let MainChoice { page, main, order } = choice;
        self.record_over(replaced, Event::Main { page, main, order }, now)?;
        Ok(())
    }

    /// The home that was chosen, while it is in the session. `None`: the founder,
    /// and if that one is gone the owner's machine with the lowest key. Always
    /// `None` on the machines of guests, who are not told.
    pub fn home_choice(&self) -> Option<MachineId> {
        let (_, home) = self.roles.home.as_ref()?;
        (self.is_owners() && self.is_own_member(*home)).then_some(*home)
    }

    /// Fails unless this machine and the new home belong to the owner.
    pub fn choose_home(&mut self, machine: MachineId, now: u64) -> Result<(), EngineError> {
        self.require_owner()?;
        self.require_own_member(machine)?;
        let before = self.roles.home.as_ref().map(|((at, ..), _)| *at);
        let asked = self.last_asked(Role::Home);
        if self.home_choice() == Some(machine) && asked <= before {
            return Ok(());
        }
        let replaced = before.max(asked);
        self.record_over(replaced, Event::SessionHome { machine }, now)?;
        Ok(())
    }

    /// When the latest open request for a role was signed. A choice made here
    /// counts as later than those, whatever the clocks say, so that every machine
    /// sees that it came after them.
    fn last_asked(&self, role: Role) -> Option<Timestamp> {
        let asked = self.roles.requests.values().filter_map(|known| known.asked);
        asked
            .filter(|asked| asked.role == role)
            .map(|asked| asked.at.0)
            .max()
    }

    /// Records a request. The daemon has checked that all three machines can be
    /// reached. Fails if both machines are the same or not this Human's.
    pub fn ask_role(
        &mut self,
        role: Role,
        holder: MachineId,
        to: MachineId,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        if role == Role::Home {
            self.require_owner()?;
        }
        self.require_own_member(holder)?;
        let name = self.require_own_member(to)?;
        if holder == to {
            return Err(EngineError::RoleHeld(name));
        }
        self.record(Event::RoleAsked { role, holder, to }, now)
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
                    since: asked.since,
                    by_holder: side(asked.holder),
                    by_receiver: side(asked.to),
                    by_page: on_pages.map(|((by, _), allow)| (*by, *allow)).collect(),
                    moved: self.moved_after(asked),
                }
            })
            .collect()
    }

    /// Whom a role was given to after `asked`.
    fn moved_after(&self, asked: Request) -> Option<MachineId> {
        let choice = match asked.role {
            Role::Main => self.roles.main.as_ref().map(|(at, new)| (*at, new.main)),
            Role::Home => self.roles.home,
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

    /// When the Human wanted to wait for the orchestrator of `chosen`.
    pub(crate) fn wait_for(&self, chosen: EntryId) -> Option<(Timestamp, u64)> {
        let ((at, ..), received) = self.roles.waits.get(&chosen)?;
        Some((*at, *received))
    }

    /// Whether a machine is in the session and belongs to this Human.
    pub(crate) fn is_own_member(&self, machine: MachineId) -> bool {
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
