//! Wishes of one person for an agent of another, and the loans that came of them.
//!
//! Everything is kept as it arrives, and judged when it is asked for: an answer can come
//! before its wish, and before this machine knows whose machine wrote it. So the order in
//! which entries arrive never matters.
//!
//! A no wins over a yes, and an end over both. Of two answers of yes the first one counts,
//! so that two machines that say yes at once lend one agent.

mod access;
mod acts;

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::Address;
use murmur_proto::{
    AgentRef, EntryId, HumanId, LendAnswer, Loan, MAX_WHY, OPEN_WISHES, PersonBond, WISH_MILLIS,
    WISHES_A_DAY, WishInfo, WishState,
};

use crate::{Engine, members::Moment};

/// `None` is the owner of the room.
type Human = Option<HumanId>;

const DAY: u64 = 24 * 60 * 60 * 1000;
/// Wishes and loans that are over and still shown.
const SHOWN: usize = 50;

#[derive(Debug)]
struct Asked {
    at: Moment,
    to: Human,
    why: String,
    millis: Option<u64>,
}

#[derive(Debug)]
struct Answered {
    at: Moment,
    to: Human,
    seen: [u8; 32],
    answer: LendAnswer,
}

#[derive(Debug, Default)]
pub(crate) struct Lends {
    asked: BTreeMap<EntryId, Asked>,
    answered: BTreeMap<EntryId, Vec<Answered>>,
    ended: BTreeMap<EntryId, Vec<Moment>>,
}

/// A wish with all that counts of what was said about it.
#[derive(Debug)]
pub(crate) struct Wish<'a> {
    pub id: EntryId,
    pub from: Human,
    pub to: Human,
    asked: &'a Asked,
    pub state: WishState,
    since: u64,
    pub loan: Option<&'a Loan>,
    /// When it was lent.
    pub lent_at: u64,
    no: &'a str,
    ended_by: Option<Human>,
}

impl Wish<'_> {
    pub(crate) fn id_millis(&self) -> u64 {
        self.asked.at.0.millis
    }
}

impl Engine {
    pub(crate) fn learn_wish(&mut self, id: EntryId, at: Moment, to: Human, bond: PersonBond) {
        let lends = &mut self.lends;
        match bond {
            // That of a changed murmur could be longer.
            PersonBond::AgentAsked { why, millis } if why.len() <= MAX_WHY => {
                let asked = Asked {
                    at,
                    to,
                    why,
                    millis,
                };
                lends.asked.insert(id, asked);
            }
            PersonBond::Answered { wish, seen, answer } => {
                let answered = Answered {
                    at,
                    to,
                    seen,
                    answer,
                };
                lends.answered.entry(wish).or_default().push(answered);
            }
            PersonBond::Ended { wish } => lends.ended.entry(wish).or_default().push(at),
            PersonBond::AgentAsked { .. } | PersonBond::Blocked { .. } => {}
        }
    }

    fn judge<'a>(&'a self, id: EntryId, asked: &'a Asked, now: u64) -> Option<Wish<'a>> {
        // Who left the room asks for nothing and has nothing.
        if !self.members.contains(id.author) {
            return None;
        }
        let (from, to) = (self.members.human(id.author)?, asked.to);
        if from == to {
            return None;
        }
        let at = asked.at.0.millis;
        let mut wish = Wish {
            id,
            from,
            to,
            asked,
            state: WishState::Waits,
            since: at,
            loan: None,
            lent_at: 0,
            no: "",
            ended_by: None,
        };
        let mark = self.mark(id);
        let counts = |one: &&Answered| {
            // Only the one who was asked answers, and only what stood there.
            self.members.human(one.at.1) == Some(to) && one.to == from && Some(one.seen) == mark
        };
        let answers = self.lends.answered.get(&id).into_iter().flatten();
        let answers: Vec<_> = answers.filter(counts).collect();
        let no = answers
            .iter()
            .filter_map(|one| match &one.answer {
                LendAnswer::No { why } => Some((one.at, why)),
                LendAnswer::Lent(_) => None,
            })
            .min();
        let yes = answers
            .iter()
            .filter_map(|one| match &one.answer {
                LendAnswer::Lent(loan) => Some((one.at, loan)),
                LendAnswer::No { .. } => None,
            })
            .min_by_key(|(at, _)| *at);
        let ended = self.lends.ended.get(&id).into_iter().flatten();
        let ended = ended
            .filter_map(|at| Some((*at, self.members.human(at.1)?)))
            .filter(|(_, by)| *by == from || *by == to)
            .min();
        if let Some((at, loan)) = yes {
            (wish.loan, wish.lent_at, wish.since) = (Some(loan), at.0.millis, at.0.millis);
        }
        wish.state = if let Some((at, why)) = no {
            (wish.no, wish.since, wish.loan) = (why, at.0.millis, None);
            WishState::Refused
        } else if let Some((at, by)) = ended {
            (wish.ended_by, wish.since) = (Some(by), at.0.millis);
            WishState::Ended
        } else if let Some((_, loan)) = yes {
            match loan.until {
                Some(until) if now >= until => {
                    wish.since = until;
                    WishState::Over
                }
                _ => WishState::Lent,
            }
        } else if now >= at.saturating_add(WISH_MILLIS) {
            wish.since = at.saturating_add(WISH_MILLIS);
            WishState::Expired
        } else {
            WishState::Waits
        };
        Some(wish)
    }

    pub(crate) fn wishes(&self, now: u64) -> Vec<Wish<'_>> {
        let asked = self.lends.asked.iter();
        let mut all: Vec<_> = asked
            .filter_map(|(id, asked)| self.judge(*id, asked, now))
            .collect();
        all.sort_by_key(|wish| std::cmp::Reverse(wish.asked.at));
        all
    }

    fn agent_wish(&self, id: EntryId, now: u64) -> Option<Wish<'_>> {
        self.judge(id, self.lends.asked.get(&id)?, now)
    }

    /// What others ask this Human for. Never more of one person than `OPEN_WISHES`, also
    /// if a changed murmur sends them in masses, and nothing of a blocked one.
    pub(crate) fn wishes_to_answer(&self, now: u64) -> Vec<Wish<'_>> {
        let own = self.human_of(self.id());
        let mut all = self.wishes(now);
        // The oldest ones count.
        all.reverse();
        let mut open: BTreeMap<Human, usize> = BTreeMap::new();
        let mut today: BTreeMap<Human, Vec<u64>> = BTreeMap::new();
        all.retain(|wish| {
            if wish.to != own || self.is_person_blocked(wish.from) {
                return false;
            }
            let at = wish.asked.at.0.millis;
            let times = today.entry(wish.from).or_default();
            times.retain(|time| time.saturating_add(DAY) > at);
            times.push(at);
            if wish.state != WishState::Waits || times.len() > WISHES_A_DAY {
                return false;
            }
            let count = open.entry(wish.from).or_default();
            *count += 1;
            *count <= OPEN_WISHES
        });
        all
    }

    fn wish_info(&self, wish: &Wish<'_>) -> WishInfo {
        let own = self.human_of(self.id());
        let is_yours = wish.from == own;
        let address = |agent: &AgentRef| {
            let named = Address {
                agent: agent.agent.clone(),
                machine: self.members.name(agent.machine)?,
            };
            Some(self.renamed_to(&named).unwrap_or(named))
        };
        WishInfo {
            id: wish.id,
            person: self.human_name(if is_yours { wish.to } else { wish.from }),
            is_yours,
            why: wish.asked.why.clone(),
            millis: wish.asked.millis,
            at: wish.asked.at.0.millis,
            state: wish.state,
            since: wish.since,
            agent: wish.loan.and_then(|loan| address(&loan.agent)),
            level: wish.loan.map(|loan| loan.level),
            until: wish.loan.and_then(|loan| loan.until),
            answer: wish.no.to_owned(),
            ended_by_you: wish.ended_by == Some(own),
        }
    }

    /// Of this Human with anybody, newest first. What is over falls out after a while.
    pub fn wish_list(&self, now: u64) -> Vec<WishInfo> {
        let own = self.human_of(self.id());
        let open: BTreeSet<_> = self
            .wishes_to_answer(now)
            .iter()
            .map(|wish| wish.id)
            .collect();
        let mut old = 0;
        let mut all = self.wishes(now);
        all.retain(|wish| {
            let is_open = matches!(wish.state, WishState::Waits | WishState::Lent);
            // What a limit holds back is not shown either.
            let is_told = wish.from == own
                || wish.to == own && (wish.state != WishState::Waits || open.contains(&wish.id));
            old += usize::from(is_told && !is_open);
            is_told && (is_open || old <= SHOWN)
        });
        all.iter().map(|wish| self.wish_info(wish)).collect()
    }

    /// For the Inbox, oldest first.
    pub fn wishes_waiting(&self, now: u64) -> Vec<WishInfo> {
        let open = self.wishes_to_answer(now);
        open.iter().map(|wish| self.wish_info(wish)).collect()
    }

    /// When somebody last answered a wish of this Human or ended a loan, by person.
    pub(crate) fn wishes_answered(&self, now: u64) -> BTreeMap<Human, u64> {
        let own = self.human_of(self.id());
        let mut latest = BTreeMap::new();
        for wish in self.wishes(now) {
            let other = if wish.from == own { wish.to } else { wish.from };
            let is_news = match wish.state {
                WishState::Refused | WishState::Lent => wish.from == own,
                WishState::Ended => wish.loan.is_some() && wish.ended_by == Some(other),
                WishState::Waits | WishState::Expired | WishState::Over => false,
            };
            if is_news && (wish.from == own || wish.to == own) {
                let at = latest.entry(other).or_insert(wish.since);
                *at = wish.since.max(*at);
            }
        }
        latest
    }
}
