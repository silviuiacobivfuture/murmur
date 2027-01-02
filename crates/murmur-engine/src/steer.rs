//! How the Human steers agents: questions they ask, notes on decisions, and the
//! agent that coordinates the others.

use murmur_core::{Address, Label, MachineId, Recipient};
use murmur_proto::{Author, EntryId, Event, Item, Question, Sender};

use crate::{Draft, Engine, EngineError, Lead, engine::MAX_TEXT, leads::Choice, members::Moment};

/// Longest reason, and longest answer to choose from.
pub(crate) const MAX_REASON: usize = 4 * 1024;
const MAX_OPTIONS: usize = 8;
const MAX_OPTION: usize = 200;
/// Unanswered questions of one agent. A stuck one must not flood the Human.
const MAX_QUESTIONS: usize = 20;
/// How much an agent hears of its own words, in letters.
const MOST_QUOTED: usize = 200;

/// The latest choice, so machines that hear of them in any order agree.
#[derive(Debug, Clone)]
pub(crate) struct Chosen {
    at: Moment,
    machine: MachineId,
    agent: Label,
}

impl Chosen {
    pub(crate) fn lead(&self) -> Lead {
        let (_, author, sequence) = self.at;
        Lead {
            chosen: EntryId { author, sequence },
            machine: self.machine,
            agent: self.agent.clone(),
            at: self.at.0.millis,
        }
    }
}

impl From<(Moment, &Choice)> for Chosen {
    fn from((at, choice): (Moment, &Choice)) -> Self {
        Self {
            at,
            machine: choice.machine,
            agent: choice.agent.clone(),
        }
    }
}

/// Cuts a text at a character boundary.
pub(crate) fn cut(text: &str, limit: usize) -> String {
    text[..text.floor_char_boundary(limit)].trim().to_owned()
}

impl Engine {
    /// Asks the Human something. Their answer comes as a message.
    pub fn ask_human(
        &mut self,
        claude_session: &str,
        text: &str,
        why: &str,
        options: Vec<String>,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        if text.len() > MAX_TEXT {
            return Err(EngineError::TextTooLong(text.len()));
        }
        let from = self.address(claude_session)?.agent;
        let open = self.questions();
        let own = self.id();
        let asked = open.iter().filter(|item| {
            item.id.author == own
                && matches!(&item.event, Event::Question(question) if question.from == from)
        });
        if asked.count() >= MAX_QUESTIONS {
            return Err(EngineError::TooManyQuestions);
        }
        let mut options: Vec<_> = options.iter().map(|o| cut(o, MAX_OPTION)).collect();
        options.retain(|option| !option.is_empty());
        options.truncate(MAX_OPTIONS);
        let question = Question {
            from,
            text: text.to_owned(),
            why: cut(why, MAX_REASON),
            options,
        };
        self.record(Event::Question(question), now)
    }

    /// Questions on any machine that the Human has not answered, oldest first.
    pub fn questions(&self) -> Vec<Item> {
        // One that cannot be read now is shown again later.
        self.items(self.open_questions().collect())
            .unwrap_or_default()
    }

    /// The same, without reading them.
    pub(crate) fn open_questions(&self) -> impl Iterator<Item = EntryId> + '_ {
        self.messages.unanswered().filter(|id| {
            self.members.counts(*id)
                && self.members.contains(id.author)
                && self.is_same_human(id.author)
                && !self.is_answered(*id)
        })
    }

    /// Whether the Human of this machine wrote an answer to a question.
    pub(crate) fn is_answered(&self, question: EntryId) -> bool {
        self.history.is_replied_by(question, |reply| {
            self.is_same_human(reply.author) && self.messages.is_from_user(reply)
        })
    }

    pub(crate) fn is_question(&self, id: EntryId) -> bool {
        self.messages.is_question(id)
    }

    /// As `decide`, and tells the agent concerned what the Human thinks: the
    /// sender if the message was denied, else the one who gets it.
    pub fn decide_with(
        &mut self,
        message: EntryId,
        allow: bool,
        note: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let note = note.trim();
        let open = self.messages.open_message(message).cloned();
        self.transact(now, |engine| {
            engine.decide(message, allow, now)?;
            let (Some(open), false) = (open, note.is_empty()) else {
                return Ok(());
            };
            let Sender::Agent(sender) = open.from else {
                return Ok(());
            };
            let Some(machine) = engine.members.name(message.author) else {
                return Ok(());
            };
            let sender = Address {
                agent: sender,
                machine,
            };
            let mut to = open.to;
            if let Some(name) = engine.members.name(open.machine) {
                to.machine = name;
            }
            let (to, text) = if allow {
                (to, format!("About the message from {sender}: {note}"))
            } else {
                let text = format!("I did not allow your message to {to}. {note}");
                (sender, text)
            };
            let to = engine.renamed_to(&to).unwrap_or(to);
            let draft = Draft {
                text,
                reply_to: Some(message),
                ..Draft::default()
            };
            match engine.send(Sender::User, &Recipient::Agent(to), draft, now) {
                // It left in the meantime. The decision still counts.
                Ok(_) | Err(EngineError::UnknownAgent(_)) => Ok(()),
                Err(error) => Err(error),
            }
        })
    }

    /// Says no to a change, and tells the agent that asked for it what the Human thinks.
    pub fn refuse_change(
        &mut self,
        change: EntryId,
        note: &str,
        now: u64,
    ) -> Result<(), EngineError> {
        let note = note.trim();
        let mut asked = self.changes().into_iter();
        let asked = asked.find(|asked| asked.id == change);
        self.transact(now, |engine| {
            engine.answer_change(change, false, "", now)?;
            let (Some(asked), false) = (asked, note.is_empty()) else {
                return Ok(());
            };
            let Author::Agent(agent) = asked.by else {
                return Ok(());
            };
            let to = Address {
                agent,
                machine: asked.machine,
            };
            let to = engine.renamed_to(&to).unwrap_or(to);
            // It can have asked for several, so its own words say which one this is about.
            let why: String = asked.why.trim().chars().take(MOST_QUOTED).collect();
            let text = match why.is_empty() {
                true => format!("I said no to the change that you asked for. {note}"),
                false => {
                    format!(
                        "I said no to the change that you asked for (\u{201c}{why}\u{201d}). {note}"
                    )
                }
            };
            let draft = Draft {
                text,
                ..Draft::default()
            };
            match engine.send(Sender::User, &Recipient::Agent(to), draft, now) {
                // It left in the meantime. The no still counts.
                Ok(_) | Err(EngineError::UnknownAgent(_)) => Ok(()),
                Err(error) => Err(error),
            }
        })
    }

    /// The agent that coordinates the others, while there is one.
    pub fn lead(&self) -> Option<Address> {
        let chosen = self.lead.as_ref()?;
        let address = Address {
            agent: chosen.agent.clone(),
            machine: self.members.name(chosen.machine)?,
        };
        let is_there = self.members.contains(chosen.machine)
            && self.lead_removed().is_none()
            && self.require_agent(&address).is_ok();
        is_there.then_some(address)
    }

    /// Makes an agent on any machine the lead instead of the present one.
    pub fn set_lead(&mut self, agent: &Address, now: u64) -> Result<(), EngineError> {
        self.require_agent(agent)?;
        self.require_owner()?;
        let machine = self.require_machine(&agent.machine)?;
        // It speaks for the owner, so it is one of theirs.
        self.require_same_human(machine)?;
        if self.lead().as_ref() != Some(agent) {
            self.choose(machine, agent.agent.clone(), now)?;
        }
        Ok(())
    }

    pub(crate) fn choose(
        &mut self,
        machine: MachineId,
        agent: Label,
        now: u64,
    ) -> Result<(), EngineError> {
        // Later than all that murmur did by itself, or that would count again.
        let replaced = self.board.people.choices.last().map(|at| at.0);
        self.transact(now, |engine| {
            engine.record_over(replaced, Event::Lead { machine, agent }, now)?;
            // The name goes with the role.
            engine.free_lead_names(now)
        })
    }

    /// Follows an agent here that was enabled or has a new name. The first one
    /// of a room becomes the lead by itself, but only once: who follows that one is
    /// for `take_lead` and the Human.
    pub(crate) fn follow_lead(
        &mut self,
        old: Option<&Label>,
        new: &Label,
        now: u64,
    ) -> Result<(), EngineError> {
        if !self.is_owners() {
            return Ok(());
        }
        let own = self.id();
        let was_this = self
            .lead
            .as_ref()
            .is_some_and(|chosen| chosen.machine == own && Some(&chosen.agent) == old);
        // One that the Human removed is an agent like any other when it is back.
        let was_this = was_this && self.lead_removed().is_none();
        if was_this && old != Some(new) {
            return self.rename_lead(new.clone(), now);
        }
        if self.lead.is_none() {
            self.choose(own, new.clone(), now)?;
        }
        Ok(())
    }

    fn is_chosen_here(&self, agent: &Label) -> bool {
        let own = self.id();
        let chosen = self.lead.as_ref();
        chosen.is_some_and(|chosen| chosen.machine == own && chosen.agent == *agent)
    }

    /// Whether an agent here, by its present name, is the lead. One that is new
    /// is as good as that if the room never had a lead, see `follow_lead`.
    pub(crate) fn may_be_called_lead(&self, agent: Option<&Label>) -> bool {
        match agent {
            Some(agent) => self.is_chosen_here(agent),
            None => self.is_owners() && self.lead.is_none(),
        }
    }

    /// Before an agent here is removed. The choice goes by name, so if it leads,
    /// no other one may get its name while it stays chosen.
    pub(crate) fn reserve_lead(&mut self, claude_session: &str, name: &Label) {
        if self.is_chosen_here(name) {
            self.agents.reserved = Some((name.clone(), claude_session.to_owned()));
        }
    }

    /// Frees that name once somebody else was chosen.
    pub(crate) fn release_lead(&mut self) {
        let reserved = self.agents.reserved.as_ref();
        if reserved.is_some_and(|(name, _)| !self.is_chosen_here(name)) {
            self.agents.reserved = None;
        }
    }
}
