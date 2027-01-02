//! Where every message is on its way.
//!
//! The receiving machine reports how far a message got. Its sender may give up
//! on it, and so does everyone once the receiving machine is removed. A final
//! report by the receiver beats giving up, in whichever order they arrive.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use murmur_core::{Clock, MachineId, Timestamp};
use murmur_proto::{Delivery, EntryId, HumanId, Message, Reason, Sender};

use crate::members::Moment;

mod asides;
mod back;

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
    /// When it arrived, if this machine receives it.
    here_since: Option<u64>,
    written: Timestamp,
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

#[derive(Debug)]
struct Decided {
    at: Moment,
    received: u64,
    allow: bool,
}

/// Holds only messages that still have a body, so it is as large as the history.
#[derive(Debug, Default)]
pub(crate) struct Messages {
    /// Those that have not reached a final state.
    open: BTreeMap<EntryId, Open>,
    /// Which of the open ones are for a subagent, by its ID. Their agents never
    /// get them, so only `open_asides` and `all_open` give them.
    asides: BTreeMap<EntryId, String>,
    tracked: HashMap<EntryId, Tracked>,
    /// Reports about messages that have not arrived here yet.
    early: BTreeMap<(EntryId, MachineId), Delivery>,
    /// The answers to each approval request by each Human, one of each machine.
    /// Only one Human may decide, but the request can arrive after the answers.
    /// The earliest one counts.
    decisions: BTreeMap<(EntryId, Option<HumanId>), Vec<Decided>>,
    /// By message, which often arrives just after its reason.
    reasons: BTreeMap<EntryId, Known>,
    questions: BTreeSet<EntryId>,
    /// By the Human who wrote them. Some have not arrived here yet.
    taken_back: BTreeSet<EntryId>,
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

    /// `is_here`: this machine receives it, and so decides who may answer.
    pub(crate) fn add(
        &mut self,
        id: EntryId,
        written: Timestamp,
        message: Message,
        since: u64,
        given_up: bool,
        is_here: bool,
    ) {
        if is_here {
            self.drop_early_decisions(id, since);
        }
        let early = self.early.remove(&(id, message.machine));
        let tracked = Tracked {
            receiver: message.machine,
            from_user: message.from == Sender::User,
            hops: message.hops,
            here_since: is_here.then_some(since),
            written,
            reported: early.unwrap_or(Delivery::Queued),
            given_up: given_up || self.taken_back.contains(&id),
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

    /// This machine asks the Human, so nothing honest answers before it has the
    /// message. A stolen machine could otherwise allow messages that are written
    /// after it was removed. The stored log is not read in the order in which it
    /// arrived, but says when that was.
    fn drop_early_decisions(&mut self, message: EntryId, since: u64) {
        let is_reading = self.reading;
        let known = self.decisions.range((message, None)..);
        let known = known.map(|(key, _)| *key);
        let about: Vec<_> = known.take_while(|(about, _)| *about == message).collect();
        for key in about {
            let Some(decided) = self.decisions.get_mut(&key) else {
                continue;
            };
            decided.retain(|one| is_reading && one.received >= since);
            if decided.is_empty() {
                self.decisions.remove(&key);
            }
        }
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
            self.asides.remove(&id);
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
        self.close_asides();
    }

    /// Messages from or to `own` that waited too long, with who gets them and since
    /// when they wait.
    pub(crate) fn overdue(&mut self, own: MachineId, now: u64) -> Vec<(EntryId, MachineId, u64)> {
        let mut overdue = Vec::new();
        for (id, open) in &mut self.open {
            // It arrived while this machine's clock was ahead.
            if open.since > now.saturating_add(Clock::MAX_SKEW_MILLIS) {
                open.since = now;
            }
            let is_ours = id.author == own || open.message.machine == own;
            if is_ours && now.saturating_sub(open.since) >= MESSAGE_LIFETIME_MILLIS {
                overdue.push((*id, open.message.machine, open.since));
            }
        }
        overdue
    }

    pub(crate) fn forget(&mut self, id: EntryId) {
        self.open.remove(&id);
        self.asides.remove(&id);
        self.tracked.remove(&id);
        self.decisions.retain(|(about, _), _| *about != id);
        self.reasons.remove(&id);
        self.questions.remove(&id);
        self.taken_back.remove(&id);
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
        self.taken_back
            .retain(|id| tracked.contains_key(id) || !is_gone(*id));
    }

    pub(crate) fn is_from_agent(&self, id: EntryId) -> bool {
        self.tracked.get(&id).is_some_and(|one| !one.from_user)
    }

    pub(crate) fn is_known(&self, id: EntryId) -> bool {
        self.tracked.contains_key(&id)
    }

    pub(crate) fn is_open(&self, id: EntryId) -> bool {
        self.open.contains_key(&id)
    }

    /// Those for agents.
    pub(crate) fn open(&self) -> impl Iterator<Item = (EntryId, &Message, Delivery)> {
        self.all_open()
            .filter(|(id, ..)| !self.asides.contains_key(id))
    }

    /// The same, with when this machine first had each.
    pub(crate) fn open_since(&self) -> impl Iterator<Item = (EntryId, &Message, Delivery, u64)> {
        self.open().filter_map(|(id, message, state)| {
            let since = self.open.get(&id)?.since;
            Some((id, message, state, since))
        })
    }

    pub(crate) fn all_open(&self) -> impl Iterator<Item = (EntryId, &Message, Delivery)> {
        self.open.iter().filter_map(|(id, open)| {
            let state = self.tracked.get(id)?.state();
            Some((*id, &open.message, state))
        })
    }

    /// One for an agent.
    pub(crate) fn open_message(&self, id: EntryId) -> Option<&Message> {
        let open = self.open.get(&id);
        open.filter(|_| !self.asides.contains_key(&id))
            .map(|open| &open.message)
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

    pub(crate) fn has_one_of_an_agent(&self) -> bool {
        self.tracked.values().any(|message| !message.from_user)
    }

    pub(crate) fn is_from_user(&self, message: EntryId) -> bool {
        self.tracked.get(&message).is_some_and(|m| m.from_user)
    }

    pub(crate) fn decide(
        &mut self,
        id: EntryId,
        human: Option<HumanId>,
        at: Moment,
        received: u64,
        allow: bool,
    ) {
        let tracked = self.tracked.get(&id);
        if tracked.is_none() && !self.reading && self.decisions.len() >= MAX_EARLY {
            return;
        }
        // See `drop_early_decisions`.
        let since = tracked.and_then(|message| message.here_since);
        if self.reading && since.is_some_and(|since| received < since) {
            return;
        }
        let decided = Decided {
            at,
            received,
            allow,
        };
        let all = self.decisions.entry((id, human)).or_default();
        let (_, author, _) = at;
        match all.iter_mut().find(|one| one.at.1 == author) {
            Some(held) if held.at <= at => {}
            Some(held) => *held = decided,
            None => all.push(decided),
        }
    }

    /// Elsewhere than where the message is, answers can overtake it. One that is
    /// older than the message itself does not count there either, or the Human
    /// could not answer there any more.
    pub(crate) fn decision(&self, id: EntryId, human: Option<HumanId>) -> Option<bool> {
        let message = self.tracked.get(&id)?;
        let is_later = |one: &&Decided| message.here_since.is_some() || one.at.0 > message.written;
        let all = self.decisions.get(&(id, human))?.iter().filter(is_later);
        all.min_by_key(|one| one.at).map(|one| one.allow)
    }

    pub(crate) fn written(&self, id: EntryId) -> Option<Timestamp> {
        self.tracked.get(&id).map(|message| message.written)
    }
}
