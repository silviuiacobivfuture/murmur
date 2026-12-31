//! Proposals for texts: by agents to their Human, and by a Human for the agent of
//! another one. Until who decides says yes, they change nothing.

mod answer;

use std::collections::BTreeMap;

use murmur_core::MachineId;
use murmur_proto::{
    AgentRef, Author, CONTEXT_TOLD_MILLIS, CONTEXT_WISHES_PER_DAY, ContextAnswer, ContextEnd,
    ContextEvent, ContextOf, ContextProposal, ContextRefused, ContextWish, EntryId, Event, HumanId,
    MAX_CONTEXT_NOTE, Packed, REFUSED_MILLIS,
};

use crate::{Engine, EngineError, members::Moment};

const DAY_MILLIS: u64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone)]
struct Wish {
    of: ContextOf<AgentRef>,
    by: Author,
    wish: ContextWish,
    /// When it was made, by the clock of its machine, and when it came here.
    at: u64,
    received: u64,
}

#[derive(Debug, Clone)]
struct End {
    at: Moment,
    answer: ContextAnswer,
}

#[derive(Debug, Default)]
pub(super) struct Wishes {
    asked: BTreeMap<EntryId, Wish>,
    /// Kept apart, since an answer can come before what it answers.
    ends: BTreeMap<EntryId, Vec<End>>,
}

/// Who wants something: one agent, or a Human with all of their machines.
#[derive(Debug, PartialEq, Eq)]
enum Asker {
    Agent(AgentRef),
    Human(Option<HumanId>),
}

/// What became of a proposal.
#[derive(Debug, Clone, Default)]
struct Outcome {
    answer: Option<ContextAnswer>,
    is_withdrawn: bool,
    is_seen: bool,
}

impl Wishes {
    pub(super) fn learn(&mut self, at: Moment, received: u64, event: &ContextEvent) {
        let (time, author, sequence) = at;
        match event {
            ContextEvent::Wished { of, by, wish } => {
                let Some(wish) = wish.read().ok().filter(|wish| wish.check().is_ok()) else {
                    return;
                };
                let wish = Wish {
                    of: of.clone(),
                    by: by.clone(),
                    wish,
                    at: time.millis,
                    received,
                };
                self.asked.insert(EntryId { author, sequence }, wish);
            }
            ContextEvent::Answered { wish, answer, .. } => {
                if let Ok(mut answer) = answer.read() {
                    answer.at = time.millis;
                    answer.note = answer.note.chars().take(MAX_CONTEXT_NOTE).collect();
                    self.ends.entry(*wish).or_default().push(End { at, answer });
                }
            }
            ContextEvent::Set(_) | ContextEvent::Shown { .. } => {}
        }
    }
}

impl Engine {
    fn asker(&self, id: EntryId, wish: &Wish) -> Asker {
        match &wish.by {
            Author::Agent(agent) => Asker::Agent(AgentRef {
                machine: id.author,
                agent: agent.clone(),
            }),
            Author::Human | Author::Somebody => Asker::Human(self.human_of(id.author)),
        }
    }

    /// Whether the Human of `machine` decides about a text.
    fn decides(&self, of: &ContextOf<AgentRef>, asked: EntryId, machine: MachineId) -> bool {
        match of {
            ContextOf::Agent(agent) => self.members.same_human(agent.machine, machine),
            // Only within one Human, since others do not get to see them.
            ContextOf::Global | ContextOf::Room => self.members.same_human(asked.author, machine),
        }
    }

    /// Whether whoever asked may ask for this at all, and all of it is still there.
    fn is_wish_valid(&self, id: EntryId, wish: &Wish) -> bool {
        let is_foreign = !self.decides(&wish.of, id, id.author);
        self.members.contains(id.author)
            && !(is_foreign && matches!(wish.by, Author::Agent(_)))
            && match &wish.of {
                ContextOf::Agent(agent) => {
                    self.members.contains(agent.machine) && self.named_text(&wish.of).is_some()
                }
                ContextOf::Room => self.members.is_owners(id.author),
                ContextOf::Global => true,
            }
    }

    fn outcome_of(&self, id: EntryId, wish: &Wish) -> Outcome {
        let mut outcome = Outcome::default();
        let mut ends: Vec<_> = self
            .contexts
            .wishes
            .ends
            .get(&id)
            .into_iter()
            .flatten()
            .collect();
        ends.sort_by_key(|end| end.at);
        for End { at, answer } in ends {
            let (_, author, _) = *at;
            let is_asker = self.members.same_human(author, id.author);
            match answer.how {
                ContextEnd::Seen => outcome.is_seen |= is_asker,
                ContextEnd::Withdrawn => {
                    outcome.is_withdrawn |= is_asker && outcome.answer.is_none();
                }
                // The first one counts, wherever it was given.
                ContextEnd::Accepted | ContextEnd::Changed | ContextEnd::Refused => {
                    let counts = self.decides(&wish.of, id, author) && !outcome.is_withdrawn;
                    if counts && outcome.answer.is_none() {
                        outcome.answer = Some(answer.clone());
                    }
                }
            }
        }
        outcome
    }

    /// Those that make sense, with what became of them. The oldest first.
    fn all_wishes(&self) -> Vec<(EntryId, &Wish, Outcome)> {
        let valid = self.contexts.wishes.asked.iter();
        let valid = valid.filter(|(id, wish)| self.is_wish_valid(**id, wish));
        let mut all: Vec<_> = valid
            .map(|(id, wish)| (*id, wish, self.outcome_of(*id, wish)))
            .collect();
        all.sort_by_key(|(id, wish, _)| (wish.at, *id));
        // A machine that does not keep to the limit is not heard either.
        let mut made: Vec<(Asker, u64)> = Vec::new();
        all.retain(|(id, wish, _)| {
            if self.decides(&wish.of, *id, id.author) {
                return true;
            }
            let asker = self.asker(*id, wish);
            let since = wish.received.saturating_sub(DAY_MILLIS);
            let same = made.iter().filter(|(who, at)| *who == asker && *at > since);
            let is_within = same.count() < CONTEXT_WISHES_PER_DAY;
            if is_within {
                made.push((asker, wish.received));
            }
            is_within
        });
        all
    }

    /// Those that wait. A newer one of the same asker for the same text replaces the
    /// older one.
    fn open_wishes(&self) -> Vec<(EntryId, &Wish)> {
        let mut open: Vec<(EntryId, &Wish)> = Vec::new();
        for (id, wish, outcome) in self.all_wishes() {
            let asker = self.asker(id, wish);
            open.retain(|(other, held)| {
                self.asker(*other, held) != asker
                    || self.present(&held.of) != self.present(&wish.of)
            });
            if outcome.answer.is_none() && !outcome.is_withdrawn {
                open.push((id, wish));
            }
        }
        open
    }

    /// The text with the name that its agent has now.
    fn present(&self, of: &ContextOf<AgentRef>) -> ContextOf<AgentRef> {
        match of {
            ContextOf::Agent(agent) => {
                let new = self.room_state().new_name(agent);
                ContextOf::Agent(new.unwrap_or_else(|| agent.clone()))
            }
            other => other.clone(),
        }
    }

    /// Leaves a proposal.
    pub(crate) fn wish(
        &mut self,
        by: Author,
        of: ContextOf<AgentRef>,
        wish: ContextWish,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        self.require_author(&by)?;
        wish.check()?;
        let own = self.id();
        let is_foreign = self.require_own_text(&of).is_err();
        if is_foreign {
            match (&of, &by) {
                (ContextOf::Agent(_), Author::Agent(_)) => {
                    return Err(ContextRefused::OnlyHumans.into());
                }
                (ContextOf::Agent(_), _) => {}
                (ContextOf::Global | ContextOf::Room, _) => self.require_own_text(&of)?,
            }
        } else {
            let versions = self.text_versions(&of);
            let held = versions.first().map_or("", |one| &one.text);
            let result = wish.over(held);
            if result == held {
                return Err(ContextRefused::Same.into());
            }
            murmur_proto::check_context(&result)?;
        }
        let new = Wish {
            of: of.clone(),
            by: by.clone(),
            wish,
            at: now,
            received: now,
        };
        let id = EntryId {
            author: own,
            sequence: 0,
        };
        let asker = self.asker(id, &new);
        let is_same =
            |other: &Wish| (other.wish.way, &other.wish.text) == (new.wish.way, &new.wish.text);
        let mut today = 0;
        for (id, held, outcome) in self.all_wishes() {
            if self.asker(id, held) != asker {
                continue;
            }
            let is_foreign = !self.decides(&held.of, id, id.author);
            today += usize::from(is_foreign && held.at.saturating_add(DAY_MILLIS) > now);
            let refused = outcome.answer.filter(|end| end.how == ContextEnd::Refused);
            let is_recent = refused.is_some_and(|end| end.at.saturating_add(REFUSED_MILLIS) > now);
            if is_recent && self.present(&held.of) == of && is_same(held) {
                return Err(ContextRefused::Repeated.into());
            }
        }
        let open = self.open_wishes().into_iter();
        let mut open = open.filter(|(id, held)| {
            self.asker(*id, held) == asker && self.present(&held.of) == of && is_same(held)
        });
        if let Some((id, _)) = open.next() {
            return Ok(id);
        }
        drop(open);
        if is_foreign && today >= CONTEXT_WISHES_PER_DAY {
            return Err(ContextRefused::TooMany.into());
        }
        let wish = Packed::new(&new.wish).map_err(|_| EngineError::Internal)?;
        self.record_for_room(Event::Context(ContextEvent::Wished { of, by, wish }), now)
    }

    /// As `wish`, with the text named as people do.
    pub fn propose_context(
        &mut self,
        by: Author,
        of: ContextOf,
        wish: ContextWish,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let of = self.meant_text(of)?;
        self.wish(by, of, wish, now)
    }

    fn proposal(
        &self,
        id: EntryId,
        wish: &Wish,
        answer: Option<ContextAnswer>,
    ) -> Option<ContextProposal> {
        let of = self.present(&wish.of);
        let is_yours = self.decides(&of, id, self.id());
        let shown = match &of {
            ContextOf::Agent(agent) if !is_yours => self
                .room_state()
                .shown
                .get(agent)
                .map(|text| (text.clone(), String::new())),
            _ if is_yours => {
                let held = self.text_versions(&of).into_iter().next();
                Some(held.map_or(Default::default(), |held| (held.text, held.id)))
            }
            _ => None,
        };
        let is_foreign = !self.is_same_human(id.author);
        let human = is_foreign.then(|| self.human_name(self.human_of(id.author)));
        let machine = self.members.name(id.author)?;
        Some(ContextProposal {
            id,
            of: self.named_text(&of)?,
            by: wish.by.clone(),
            // Somebody else is never shown as if they were this Human.
            human: human.map(|name| name.unwrap_or_else(|| machine.clone())),
            machine,
            at: wish.at,
            way: wish.wish.way,
            text: wish.wish.text.clone(),
            why: wish.wish.why.clone(),
            is_yours,
            result: shown.as_ref().map(|(now, _)| wish.wish.over(now)),
            over: shown.as_ref().map_or(String::new(), |(_, id)| id.clone()),
            now: shown.map(|(now, _)| now),
            answer,
        })
    }

    /// What waits for this Human or was asked by them, and the answers to that which
    /// they did not read yet. The oldest first.
    pub fn context_proposals(&self, now: u64) -> Vec<ContextProposal> {
        let open = self.open_wishes().into_iter();
        let open = open.map(|(id, wish)| (id, wish, None));
        let answered = self.all_wishes().into_iter().filter_map(|(id, wish, end)| {
            let answer = end.answer.filter(|_| !end.is_seen)?;
            // Of their agents the Human answered themselves.
            let is_told = answer.at.saturating_add(CONTEXT_TOLD_MILLIS) > now
                && !self.decides(&wish.of, id, self.id());
            is_told.then_some((id, wish, Some(answer)))
        });
        let mut all: Vec<_> = open
            .chain(answered)
            .filter(|(id, wish, _)| {
                self.is_same_human(id.author) || self.decides(&wish.of, *id, self.id())
            })
            .filter_map(|(id, wish, answer)| self.proposal(id, wish, answer))
            .collect();
        all.sort_by_key(|one| (one.at, one.id));
        all
    }

    /// One of `context_proposals`, for whoever just made it.
    pub fn context_proposal(&self, id: EntryId) -> Result<ContextProposal, EngineError> {
        let mut open = self.open_wishes().into_iter();
        let found = open.find(|(open, _)| *open == id);
        let found = found.and_then(|(id, wish)| self.proposal(id, wish, None));
        found.ok_or_else(|| ContextRefused::NoProposal.into())
    }
}
