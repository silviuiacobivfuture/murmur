//! Lets agents work together on something the Human asked for, without asking
//! about each message.
//!
//! The Human's message says whether they may. Every message that an agent writes
//! because of it names it as its task, and so do the messages of agents who get
//! those. The receiving machine checks this itself: the task must be a message
//! from the Human that allows it, and must have reached the sender's machine.

use murmur_core::Policy;
use murmur_proto::{Delivery, EntryId, MAX_HOPS, Message, Sender};

use crate::{Engine, agents::Answering};

impl Engine {
    /// Whether the Human already allowed this message together with its task.
    pub(crate) fn is_part_of_task(&self, id: EntryId, message: &Message) -> bool {
        message.from != Sender::User
            && message.hops < MAX_HOPS
            && self
                .messages
                .reason(id)
                .and_then(|reason| reason.task)
                .is_some_and(|task| {
                    // Another Human cannot allow it for this one's agents.
                    self.is_same_human(task.author)
                        && self.messages.may_work_together(task, id.author, |machine| {
                            self.is_same_human(machine)
                        })
                })
    }

    /// Messages that wait for approval although their task allows them. The
    /// user's message can arrive after those it led to.
    pub(crate) fn allowed_late(&mut self) -> Vec<EntryId> {
        let new = self.messages.new_tasks();
        if new.is_empty() {
            return Vec::new();
        }
        let own = self.id();
        let mut late = Vec::new();
        for (id, message, state) in self.messages.open() {
            let task = self.messages.reason(id).and_then(|reason| reason.task);
            if message.machine == own
                && state == Delivery::AwaitingApproval
                && task.is_some_and(|task| new.contains(&task))
                && self.is_part_of_task(id, message)
            {
                late.push((id, message.to.agent.clone()));
            }
        }
        let machine_policy = self.agents.machine_policy;
        late.retain(|(_, name)| {
            // Under any other policy it waits for a reason that still holds.
            self.agents.addressed(name).is_some_and(|agent| {
                Policy::resolve(agent.policy, machine_policy).policy == Policy::Ask
            })
        });
        late.into_iter().map(|(id, _)| id).collect()
    }

    /// What an agent works on after it was given `message`.
    pub(crate) fn work_after(
        &self,
        before: (Option<Answering>, Option<EntryId>),
        id: EntryId,
        message: &Message,
        since: u64,
    ) -> (Option<Answering>, Option<EntryId>) {
        let own = self.id();
        let (answering, task) = before;
        let continues = message.reply_to.is_some_and(|asked| {
            asked.author == own
                && answering
                    .as_ref()
                    .is_some_and(|work| asked.sequence > work.since)
                // The Human's comment on an answer starts something new.
                && (self.messages.is_known(asked) || self.is_question(asked))
        });
        if continues {
            return (answering, task);
        }
        if message.from == Sender::User {
            let work = Answering {
                to: id,
                team: message.team.clone(),
                since,
            };
            // An answer to its question allows nothing new: the task stays.
            let is_answer = message
                .reply_to
                .is_some_and(|asked| self.is_question(asked));
            let task = task.filter(|_| is_answer).or(Some(id));
            return (Some(work), task);
        }
        // Another agent started something new, maybe for the same user's task.
        let task = self.messages.reason(id).and_then(|reason| reason.task);
        (None, task)
    }
}
