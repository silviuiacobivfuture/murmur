//! What can be set and run in an agent, as far as it was asked for: its model, its effort
//! and its commands. The machine of the agent decides and does it.

mod doing;
mod fresh;

use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::{Address, Recipient};
use murmur_proto::{
    AgentState, CommandRun, DriveAsk, DriveReply, Failure, GuestAnswer, GuestAsk, MemoryFile,
    Reply, Request, ShareAsk, ShareReply, Tune, Tuned,
};

pub use self::{
    doing::{Doing, Parting},
    fresh::{Later, panel_of},
};
use crate::{
    app::App,
    control,
    share::words,
    views::{commands::Marked, tuning::Edit},
};

/// The facts of somebody else's agent have no mark, so it is asked again while it works.
const AGAIN: Duration = Duration::from_secs(2);

/// An agent that the Human can set, and where: in the shown room, or one that somebody
/// shares, by its key.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Seat {
    pub who: Address,
    pub shared: Option<String>,
}

#[derive(Default)]
pub struct Known {
    pub state: Option<AgentState>,
    pub failure: Option<Failure>,
    mark: u64,
    at: Option<Instant>,
    is_asked: bool,
    is_old: bool,
}

enum Read {
    Agent(Box<Seat>, u64),
    Room,
}

#[derive(Default)]
pub struct Driving {
    room: Option<String>,
    known: HashMap<Seat, Known>,
    wanted: RefCell<HashSet<Seat>>,
    reads: HashMap<u64, Read>,
    /// With what new agents of the room start.
    new_agents: Option<Result<Tune, Failure>>,
    wants_new_agents: Cell<bool>,
    /// What is chosen and not saved yet, by its place.
    pub edits: HashMap<String, Edit>,
    /// Agents whose subagents stand below them in the list of chats.
    pub unfolded: HashSet<Address>,
    pub marked: Marked,
    /// Waits until the conversation of this agent is known.
    later: Option<(Seat, Later)>,
    /// What is written for a `CLAUDE.md` and not saved yet, and the mark of the file that it
    /// was written for.
    pub texts: HashMap<(Address, MemoryFile), (String, Option<String>)>,
    /// How many sheets asked something.
    count: u64,
}

impl Driving {
    /// What is known of it. It is asked for after the frame if something changed.
    pub fn of(&self, seat: &Seat) -> Option<&Known> {
        self.wanted.borrow_mut().insert(seat.clone());
        self.known.get(seat)
    }

    pub fn state(&self, seat: &Seat) -> Option<&AgentState> {
        self.of(seat)?.state.as_ref()
    }

    /// For what a sheet asks, so that it knows its answer.
    pub fn number(&mut self) -> u64 {
        self.count += 1;
        self.count
    }

    pub fn new_agents(&self) -> Option<&Result<Tune, Failure>> {
        self.wants_new_agents.set(self.new_agents.is_none());
        self.new_agents.as_ref()
    }

    pub fn read_new_agents(&mut self) {
        self.new_agents = None;
    }

    /// Asks again, also after a failure.
    pub fn read_again(&mut self, seat: &Seat) {
        let known = self.known.entry(seat.clone()).or_default();
        (known.failure, known.is_old) = (None, true);
        self.wanted.borrow_mut().insert(seat.clone());
    }
}

impl App {
    /// An agent of this Human in the shown room. Nothing for a group, one that left, and
    /// one of somebody else.
    pub(crate) fn seat(&self, with: &Recipient) -> Option<Seat> {
        let Recipient::Agent(who) = with else {
            return None;
        };
        let (machine, _) = self.model.agent(who)?;
        (!machine.is_foreign).then(|| Seat {
            who: who.clone(),
            shared: None,
        })
    }

    /// What its machine says to all in the room, which needs no PIN.
    pub(crate) fn tuned(&self, who: &Address) -> Option<&Tuned> {
        let (machine, agent) = self.model.agent(who)?;
        machine.facts.as_ref()?.tunes.get(&agent.name)
    }

    /// Why nothing can be asked about it now.
    pub(crate) fn seat_is_off(&self, seat: &Seat) -> Option<String> {
        if let Some(key) = &seat.shared {
            let one = self.shares.one(key)?;
            return self.not_now(one, Some(&seat.who.machine));
        }
        let found = self.model.agent(&seat.who);
        let is_off = found.is_none_or(|(machine, _)| !machine.online);
        is_off.then(|| format!("{} cannot be reached", seat.who.machine))
    }

    pub(crate) fn seat_is_locked(&self, seat: &Seat) -> bool {
        seat.shared.is_none() && self.model.is_locked()
    }

    /// The commands that ran in the agent of a chat, oldest first.
    pub(crate) fn runs(&self, with: &Recipient) -> &[CommandRun] {
        let Some(seat) = self.seat(with).filter(|seat| !self.seat_is_locked(seat)) else {
            return &[];
        };
        self.driving.state(&seat).map_or(&[], |state| &state.runs)
    }

    /// Asks for what the views wanted. Runs after every frame.
    pub(crate) fn tend_driving(&mut self, ctx: &Context) {
        if self.driving.room != self.room {
            self.driving = Driving {
                room: self.room.clone(),
                count: self.driving.count,
                ..Driving::default()
            };
            return;
        }
        let wanted = self.driving.wanted.take();
        if !self.model.is_online() {
            return;
        }
        if self.driving.wants_new_agents.take()
            && !self
                .driving
                .reads
                .values()
                .any(|one| matches!(one, Read::Room))
            && let Some(id) = self.link.ask(Request::Drive(DriveAsk::Room))
        {
            self.driving.reads.insert(id, Read::Room);
        }
        for seat in wanted {
            if self.seat_is_locked(&seat) || self.seat_is_off(&seat).is_some() {
                continue;
            }
            let mark = match seat.shared {
                None => self.tuned(&seat.who).map_or(0, |tuned| tuned.mark),
                Some(_) => 0,
            };
            let known = self.driving.known.entry(seat.clone()).or_default();
            if known.is_asked || known.failure.is_some() {
                continue;
            }
            let runs = known.state.iter().flat_map(|state| &state.runs);
            let is_open = seat.shared.is_some() && { runs }.any(|run| run.state.is_open());
            if is_open {
                ctx.request_repaint_after(AGAIN);
            }
            let is_late = is_open && known.at.is_none_or(|at| at.elapsed() >= AGAIN);
            if known.state.is_some() && known.mark == mark && !known.is_old && !is_late {
                continue;
            }
            (known.is_asked, known.is_old) = (true, false);
            match self.look_at(&seat) {
                Some(id) => {
                    let read = Read::Agent(Box::new(seat), mark);
                    self.driving.reads.insert(id, read);
                }
                // Too much is on its way. The next frame tries again.
                None => {
                    if let Some(known) = self.driving.known.get_mut(&seat) {
                        (known.is_asked, known.is_old) = (false, true);
                    }
                }
            }
        }
    }

    fn look_at(&mut self, seat: &Seat) -> Option<u64> {
        let Some(key) = &seat.shared else {
            let agent = seat.who.clone();
            return self.link.ask(Request::Drive(DriveAsk::Look { agent }));
        };
        let room = self.shares.one(key)?.room.clone();
        let room = (!self.is_here(&room)).then_some(room);
        let request = Request::Share(ShareAsk::Guest {
            machine: seat.who.machine.clone(),
            guest: GuestAsk::Drive {
                agent: seat.who.agent.clone(),
            },
        });
        self.link.ask_in(room, request)
    }

    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn driving_answered(
        &mut self,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        let Some(read) = self.driving.reads.remove(&id) else {
            return Some(result);
        };
        let (seat, mark) = match read {
            Read::Room => {
                self.driving.new_agents = match result {
                    Ok(Reply::Drive(DriveReply::Room { tune })) => Some(Ok(tune)),
                    Ok(_) => None,
                    Err(failure) => Some(Err(failure)),
                };
                return None;
            }
            Read::Agent(seat, mark) => (*seat, mark),
        };
        let one = seat.shared.as_ref().and_then(|key| self.shares.one(key));
        let found = match result {
            Ok(Reply::Drive(DriveReply::State(state))) => Ok(*state),
            Ok(Reply::Share(ShareReply::Answer(GuestAnswer::Drive(state)))) => Ok(*state),
            Ok(Reply::Share(ShareReply::Answer(GuestAnswer::Refused(refused)))) => {
                let (owner, room) = one.map_or_else(
                    || (words::person(None), String::new()),
                    |one| (one.owner(), one.room_name.clone()),
                );
                Err(words::refused(refused, &owner, &room))
            }
            // A later version answers something else.
            Ok(_) => Err(Failure {
                code: "window.agent".into(),
                message: "the answer about this agent cannot be read".into(),
                why: "another version of murmur runs there".into(),
                fix: "update murmur on your machines".into(),
            }),
            Err(failure) => Err(failure),
        };
        let waits = self.driving.later.take_if(|(waits, _)| *waits == seat);
        let known = self.driving.known.entry(seat.clone()).or_default();
        known.is_asked = false;
        known.at = Some(Instant::now());
        match found {
            Ok(state) => {
                (known.state, known.failure, known.mark) = (Some(state), None, mark);
                if let Some((_, later)) = waits {
                    self.do_later(seat, later);
                }
            }
            // The PIN opens it, and then it is asked again.
            Err(failure) if failure.code == control::LOCKED => {
                known.is_old = true;
                self.model.unlocked = false;
            }
            Err(failure) => {
                known.failure = Some(failure.clone());
                if let Some((seat, later)) = waits {
                    self.notices.problem(later.failed(&seat), failure);
                }
            }
        }
        None
    }
}
