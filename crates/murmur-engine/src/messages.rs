//! Where every message is on its way.
//!
//! The receiving machine reports how far a message got. Its sender may give up
//! on it, and so does everyone once the receiving machine is removed. A final
//! report by the receiver beats giving up, in whichever order they arrive.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use murmur_core::{Clock, MachineId};
use murmur_proto::{Delivery, EntryId, HumanId, Message, Reason, Sender};

use crate::members::Moment;

/// Messages wait this long for their agent, then expire.
pub const MESSAGE_LIFETIME_MILLIS: u64 = 7 * 24 * 60 * 60 * 1000;
/// Reports about messages that have not arrived. They normally follow at once.
/// Does not apply while the stored log is read, where any number of reports can
/// come before their messages. Without them, those would seem to be new.
const MAX_EARLY: usize = 10_000;

#[derive(Debug)]
pub(crate) struct Open {
    pub(crate) message: Message,
    /// When this machine first had it.
    pub(crate) since: u64,
}

#[derive(Debug)]
struct Tracked {
    receiver: MachineId,
    from_user: bool,
    hops: u8,
    reported: Delivery,
    given_up: bool,
}

impl Tracked {
    fn state(&self) -> Delivery {
        if self.given_up && !self.reported.is_final() {
            Delivery::Expired
        } else {
            self.reported
        }
    }
}

/// What is kept in memory of the reason for a message.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Known {
    /// Where the rest of it can be read.
    pub(crate) entry: EntryId,
    pub(crate) task: Option<EntryId>,
    together: bool,
}

/// Holds only messages that still have a body, so it is as large as the history.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    /// Those that have not reached a final state.
    open: BTreeMap<EntryId, Open>,
    tracked: HashMap<EntryId, Tracked>,
    /// Reports about messages that have not arrived here yet.
    early: BTreeMap<(EntryId, MachineId), Delivery>,
    /// The earliest answer to each approval request by each Human. Only one of
    /// them may decide, but the request can arrive after the answers.
    decisions: BTreeMap<(EntryId, Option<HumanId>), (Moment, bool)>,
    /// By message, which often arrives just after its reason.
    reasons: BTreeMap<EntryId, Known>,
    questions: BTreeSet<EntryId>,
    /// Messages from the Human that let agents work together and just arrived.
    new_tasks: Vec<EntryId>,
    /// The stored log is being read, so the messages of early reports follow.
    reading: bool,
}

impl Messages {
    /// To be filled from the stored log, until `forget_leftovers`.
    pub(crate) fn reading() -> Self {
        Self {
            reading: true,
            ..Self::default()
        }
    }

    pub(crate) fn add(&mut self, id: EntryId, message: Message, since: u64, given_up: bool) {
        let early = self.early.remove(&(id, message.machine));
        let tracked = Tracked {
            receiver: message.machine,
            from_user: message.from == Sender::User,
            hops: message.hops,
            reported: early.unwrap_or(Delivery::Queued),
            given_up,
        };
        if !tracked.state().is_final() {
            self.open.insert(id, Open { message, since });
        }
        let is_task = tracked.from_user && self.reasons.get(&id).is_some_and(|r| r.together);
        if is_task {
            self.new_tasks.push(id);
        }
        self.tracked.insert(id, tracked);
    }

    pub(crate) fn report(&mut self, author: MachineId, id: EntryId, state: Delivery) {
        let Some(tracked) = self.tracked.get_mut(&id) else {
            if self.reading || self.early.len() < MAX_EARLY {
                let early = self.early.entry((id, author)).or_insert(state);
                if !early.is_final() {
                    *early = state;
                }
            }
            return;
        };
        if author == tracked.receiver {
            if !tracked.reported.is_final() {
                tracked.reported = state;
            }
        } else if author == id.author && state == Delivery::Expired {
            tracked.given_up = true;
        }
        if tracked.state().is_final() {
            self.open.remove(&id);
        }
    }

    /// Closes everything that waits for a machine that was removed.
    pub(crate) fn give_up_on(&mut self, machine: MachineId) {
        let tracked = &mut self.tracked;
        self.open.retain(|id, open| {
            let waits = open.message.machine == machine;
            if waits && let Some(tracked) = tracked.get_mut(id) {
                tracked.given_up = true;
            }
            !waits
        });
    }

    /// Messages from or to `own` that waited too long.
    pub(crate) fn overdue(&mut self, own: MachineId, now: u64) -> Vec<EntryId> {
        let mut overdue = Vec::new();
        for (id, open) in &mut self.open {
            // It arrived while this machine's clock was ahead.
            if open.since > now.saturating_add(Clock::MAX_SKEW_MILLIS) {
                open.since = now;
            }
            let is_ours = id.author == own || open.message.machine == own;
            if is_ours && now.saturating_sub(open.since) >= MESSAGE_LIFETIME_MILLIS {
                overdue.push(*id);
            }
        }
        overdue
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.open.remove(&id);
        self.tracked.remove(&id);
        self.decisions.retain(|(about, _), _| *about != id);
        self.reasons.remove(&id);
        self.questions.remove(&id);
    }

    /// Ends reading the log. Drops what is known only about messages for which
    /// `is_gone` holds.
    pub(crate) fn forget_leftovers(&mut self, is_gone: impl Fn(EntryId) -> bool) {
        self.reading = false;
        let tracked = &self.tracked;
        self.early.retain(|(id, _), _| !is_gone(*id));
        self.decisions
            .retain(|(id, _), _| tracked.contains_key(id) || !is_gone(*id));
        self.reasons
            .retain(|id, _| tracked.contains_key(id) || !is_gone(*id));
    }

    pub(crate) fn is_known(&self, id: EntryId) -> bool {
        self.tracked.contains_key(&id)
    }

    pub(crate) fn is_open(&self, id: EntryId) -> bool {
        self.open.contains_key(&id)
    }

    pub(crate) fn open(&self) -> impl Iterator<Item = (EntryId, &Message, Delivery)> {
        self.open.iter().filter_map(|(id, open)| {
            let state = self.tracked.get(id)?.state();
            Some((*id, &open.message, state))
        })
    }

    pub(crate) fn open_message(&self, id: EntryId) -> Option<&Message> {
        self.open.get(&id).map(|open| &open.message)
    }

    pub(crate) fn state(&self, id: EntryId) -> Option<Delivery> {
        self.tracked.get(&id).map(Tracked::state)
    }

    pub(crate) fn receiver(&self, id: EntryId) -> Option<MachineId> {
        self.tracked.get(&id).map(|message| message.receiver)
    }

    /// The hop count of a message to `receiver` that was not reported as
    /// finished. It may have expired since the agent was given it.
    pub(crate) fn unfinished_hops(&self, id: EntryId, receiver: MachineId) -> Option<u8> {
        let tracked = self.tracked.get(&id)?;
        (tracked.receiver == receiver && !tracked.reported.is_final()).then_some(tracked.hops)
    }

    pub(crate) fn explain(&mut self, message: EntryId, entry: EntryId, reason: &Reason) {
        let known = Known {
            entry,
            task: reason.task,
            together: reason.together,
        };
        // The first one was there when the message was decided about.
        self.reasons.entry(message).or_insert(known);
    }

    pub(crate) fn reason(&self, message: EntryId) -> Option<Known> {
        self.reasons.get(&message).copied()
    }

    /// Whether `task` is a message from the Human that lets the agents of
    /// `machine` write to others about it. `is_theirs` says whether a machine
    /// belongs to the Human who wrote the task.
    pub(crate) fn may_work_together(
        &self,
        task: EntryId,
        machine: MachineId,
        is_theirs: impl Fn(MachineId) -> bool,
    ) -> bool {
        let Some(user) = self.tracked.get(&task).filter(|task| task.from_user) else {
            return false;
        };
        let is_allowed = self.reasons.get(&task).is_some_and(|r| r.together);
        // It got the task from the Human, or from an agent of theirs that works
        // on it. Otherwise another Human could hand it to themselves.
        let has_it = user.receiver == machine
            || self.reasons.iter().any(|(id, reason)| {
                reason.task == Some(task)
                    && is_theirs(id.author)
                    && self.tracked.get(id).is_some_and(|m| m.receiver == machine)
            });
        is_allowed && has_it
    }

    pub(crate) fn new_tasks(&mut self) -> Vec<EntryId> {
        std::mem::take(&mut self.new_tasks)
    }

    pub(crate) fn ask(&mut self, question: EntryId) {
        self.questions.insert(question);
    }

    pub(crate) fn questions(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.questions.iter().copied()
    }

    pub(crate) fn is_from_user(&self, message: EntryId) -> bool {
        self.tracked.get(&message).is_some_and(|m| m.from_user)
    }

    pub(crate) fn decide(&mut self, id: EntryId, human: Option<HumanId>, at: Moment, allow: bool) {
        let is_early = !self.tracked.contains_key(&id);
        if is_early && !self.reading && self.decisions.len() >= MAX_EARLY {
            return;
        }
        let decision = self.decisions.entry((id, human)).or_insert((at, allow));
        if at < decision.0 {
            *decision = (at, allow);
        }
    }

    pub(crate) fn decision(&self, id: EntryId, human: Option<HumanId>) -> Option<bool> {
        self.decisions.get(&(id, human)).map(|(_, allow)| *allow)
    }
}
