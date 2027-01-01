//! Who plays. One sound at a time on all machines of the Human, and each thing once.
//!
//! A machine that knows of something asks all others that it is connected to: "may I?". It
//! plays only if each of them says yes or does not answer. A machine says no to one that
//! ranks below it, and then asks itself. A yes counts for `HOLD`, so nothing is lost if
//! the one that has it ends before it plays.
//!
//! No clock of another machine is used, and nothing here waits or sends. That is why a
//! test can try thousands of orders in which things arrive.

use std::collections::{BTreeSet, HashMap};

use murmur_core::MachineId;
use murmur_proto::{PeerSounds, PeerSoundsReply, SoundCall, SoundKind, SoundRank};

/// Milliseconds that only grow, see `Clock`.
pub(super) type At = u64;

/// How long a yes counts if nothing is heard of a sound. Longer than `ROUND`.
pub(super) const HOLD: At = 3_000;
/// A machine that got its last yes this long after it began does not play any more.
pub(super) const ROUND: At = 2_500;
/// What comes this soon after a sound, and is no more urgent, belongs to it.
pub(super) const TOGETHER: At = 10_000;
/// But a flood that does not end is heard again after this time.
pub(super) const FLOOD: At = 60_000;
/// The same for what happened while the machine was off or asleep.
const LATE: At = 10 * 60_000;
/// Two sounds never overlap.
const APART: At = 1_500;
/// How long something without a number of its own is the same thing.
const AGAIN: At = 10 * 60_000;
const KEPT: At = 24 * 60 * 60_000;
const MOST: usize = 5_000;

/// The last sound.
struct Heard {
    kind: SoundKind,
    late: bool,
    at: At,
    /// Moves on with everything that belongs to it.
    until: At,
}

struct Round {
    number: u64,
    began: At,
    rank: SoundRank,
    /// Those that wanted to play, and that this one refused.
    refused: BTreeSet<MachineId>,
}

#[derive(Default)]
pub(super) struct Floor {
    done: HashMap<u64, (At, bool)>,
    heard: Option<Heard>,
    late_until: At,
    /// Who has the yes of this machine, and how long.
    given: Option<(MachineId, At)>,
    round: Option<Round>,
    wanted: Vec<SoundCall>,
    /// It could not play, and leaves the others time to.
    rests: At,
    numbers: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Next {
    /// They count as done from now on.
    Play(Vec<SoundCall>),
    /// Ask all once more, since some gave way meanwhile.
    Again(PeerSounds),
    /// Somebody else plays, or it is over. `next` says when to look again.
    Wait,
}

impl Floor {
    /// Notes what wants a sound. `false` if there is nothing new in it.
    pub(super) fn want(&mut self, now: At, calls: &[SoundCall]) -> bool {
        self.forget(now);
        let mut is_new = false;
        for call in calls {
            if self.done.contains_key(&call.key) {
                continue;
            }
            let known = self.wanted.iter_mut().find(|known| known.key == call.key);
            if let Some(known) = known {
                // Somebody who heard of it at once knows better.
                known.late &= call.late;
            } else if self.belongs(now, call) {
                self.finish(now, &[*call]);
            } else {
                self.wanted.push(*call);
                is_new = true;
            }
        }
        is_new
    }

    /// Whether it belongs to the last sound.
    fn belongs(&self, now: At, call: &SoundCall) -> bool {
        if call.late && now < self.late_until {
            return true;
        }
        self.heard.as_ref().is_some_and(|heard| {
            let is_covered = call.late || (!heard.late && call.kind >= heard.kind);
            now < heard.until && is_covered
        })
    }

    fn finish(&mut self, now: At, calls: &[SoundCall]) {
        for call in calls {
            self.done.insert(call.key, (now, call.again));
        }
        self.wanted
            .retain(|wanted| !calls.iter().any(|call| call.key == wanted.key));
        if let Some(heard) = &mut self.heard
            && now < heard.until
        {
            heard.until = (now + TOGETHER).min(heard.at + FLOOD).max(heard.until);
        }
    }

    fn forget(&mut self, now: At) {
        self.done.retain(|_, (at, again)| {
            let kept = if *again { AGAIN } else { KEPT };
            now.saturating_sub(*at) < kept
        });
        while self.done.len() > MOST {
            let oldest = self.done.iter().min_by_key(|(_, (at, _))| *at);
            let Some(key) = oldest.map(|(key, _)| *key) else {
                return;
            };
            self.done.remove(&key);
        }
    }

    /// Takes back what is over before it was heard, such as a question that has its answer.
    pub(super) fn withdraw(&mut self, is_over: impl Fn(u64) -> bool) {
        self.wanted.retain(|call| !is_over(call.key));
    }

    /// When `begin` may have something to do. `None`: only when something new comes.
    pub(super) fn next(&self, now: At) -> Option<At> {
        if self.wanted.is_empty() {
            return None;
        }
        let round = self.round.as_ref().map(|round| round.began + HOLD);
        let given = self.given.map(|(_, until)| until);
        let apart = self.heard.as_ref().map(|heard| heard.at + APART);
        let then = round.max(given).max(apart).unwrap_or(now);
        Some(then.max(self.rests).max(now))
    }

    /// What to ask the others now, if there is something, and the number of the round.
    pub(super) fn begin(&mut self, now: At, rank: SoundRank) -> Option<(u64, PeerSounds)> {
        if self.next(now)? > now {
            return None;
        }
        // In the meantime it may have come to belong to a sound.
        for call in std::mem::take(&mut self.wanted) {
            match self.belongs(now, &call) {
                true => self.finish(now, &[call]),
                false => self.wanted.push(call),
            }
        }
        if self.wanted.is_empty() {
            return None;
        }
        self.given = None;
        self.numbers += 1;
        self.round = Some(Round {
            number: self.numbers,
            began: now,
            rank,
            refused: BTreeSet::new(),
        });
        Some((self.numbers, self.may(rank, Vec::new())))
    }

    fn may(&self, rank: SoundRank, instead: Vec<MachineId>) -> PeerSounds {
        PeerSounds::May {
            rank,
            calls: self.wanted.clone(),
            instead,
        }
    }

    /// Another machine wants to play. `own` is the rank of this one, if it can play.
    pub(super) fn asked(
        &mut self,
        now: At,
        rank: SoundRank,
        calls: &[SoundCall],
        instead: &[MachineId],
        own: Option<SoundRank>,
    ) -> PeerSoundsReply {
        self.forget(now);
        let from = rank.machine;
        let is_over =
            |call: &SoundCall| self.done.contains_key(&call.key) || self.belongs(now, call);
        let (over, open): (Vec<_>, Vec<_>) = calls.iter().copied().partition(is_over);
        self.finish(now, &over);
        if open.is_empty() {
            return PeerSoundsReply::Done;
        }
        if let Some(round) = &mut self.round
            && now < round.began + HOLD
        {
            if round.rank < rank {
                round.refused.insert(from);
                self.want(now, &open);
                return PeerSoundsReply::Mine;
            }
            // It gives way in the middle of its own round.
            self.round = None;
            self.given = Some((from, now + HOLD));
            return PeerSoundsReply::Yes;
        }
        if let Some((other, until)) = self.given
            && now < until
            && !instead.contains(&other)
        {
            // Once given, it stays given, however the ranks change meanwhile.
            return match other == from {
                true => PeerSoundsReply::Yes,
                false => PeerSoundsReply::Given(other),
            };
        }
        if let Some(own) = own.filter(|own| *own < rank) {
            self.want(now, &open);
            // It begins its own round at once, and says there that this one gave way.
            self.given = None;
            self.numbers += 1;
            self.round = Some(Round {
                number: self.numbers,
                // `resume` begins it.
                began: now,
                rank: own,
                refused: BTreeSet::from([from]),
            });
            return PeerSoundsReply::Mine;
        }
        self.round = None;
        self.given = Some((from, now + HOLD));
        PeerSoundsReply::Yes
    }

    /// After `Mine`: what this machine asks the others for itself. A round that runs
    /// already takes the new calls with it when it ends.
    pub(super) fn resume(&mut self, before: u64) -> Option<(u64, PeerSounds)> {
        let round = self.round.as_ref().filter(|round| round.number > before)?;
        let instead = round.refused.iter().copied().collect();
        Some((round.number, self.may(round.rank, instead)))
    }

    /// The number of the last round.
    pub(super) fn number(&self) -> u64 {
        self.numbers
    }

    /// What the others said. One that did not answer is left out.
    pub(super) fn answered(
        &mut self,
        now: At,
        number: u64,
        asked: &[SoundCall],
        answers: &[(MachineId, PeerSoundsReply)],
    ) -> Next {
        // It gave way meanwhile, or another round began.
        let Some(round) = self.round.as_ref().filter(|round| round.number == number) else {
            return Next::Wait;
        };
        let late = now > round.began + ROUND;
        let said = |wanted: &PeerSoundsReply| answers.iter().any(|(_, said)| said == wanted);
        if said(&PeerSoundsReply::Done) {
            self.round = None;
            self.finish(now, asked);
            return Next::Wait;
        }
        if let Some((better, _)) = answers
            .iter()
            .find(|(_, said)| *said == PeerSoundsReply::Mine)
        {
            self.given = Some((*better, now + HOLD));
            self.round = None;
            return Next::Wait;
        }
        let gave_way = |machine: &MachineId| {
            let yes = (*machine, PeerSoundsReply::Yes);
            round.refused.contains(machine) || answers.contains(&yes)
        };
        let given: Vec<_> = answers
            .iter()
            .filter_map(|(_, said)| match said {
                PeerSoundsReply::Given(other) => Some(*other),
                _ => None,
            })
            .collect();
        if late || !given.iter().all(gave_way) {
            // Whoever has that yes is not connected to this machine, or it took too long.
            self.round = None;
            self.given = given.first().map(|other| (*other, now + HOLD));
            return Next::Wait;
        }
        if !given.is_empty() {
            let mut instead: BTreeSet<_> = round.refused.clone();
            instead.extend(given);
            return Next::Again(self.may(round.rank, instead.into_iter().collect()));
        }
        // The very same lock that `asked` runs under, so nobody got a yes in between.
        let calls = std::mem::take(&mut self.wanted);
        self.round = None;
        self.heard(now, &calls);
        Next::Play(calls)
    }

    /// There was a sound for these, here or on another machine.
    pub(super) fn heard(&mut self, now: At, calls: &[SoundCall]) {
        let kinds = calls.iter().map(|call| call.kind);
        let Some(kind) = kinds.min() else { return };
        let late = calls.iter().all(|call| call.late);
        self.given = None;
        self.finish(now, calls);
        if late {
            self.late_until = now + LATE;
        }
        self.heard = Some(Heard {
            kind,
            late,
            at: now,
            until: now + TOGETHER,
        });
    }

    /// Whoever had the yes could not play. Another one may try at once.
    pub(super) fn failed(&mut self, now: At, from: MachineId, calls: &[SoundCall]) {
        self.given = self.given.filter(|(other, _)| *other != from);
        for call in calls {
            self.done.remove(&call.key);
        }
        self.want(now, calls);
    }

    /// This machine could not play. The others hear of it, and it asks again only if
    /// nobody else does.
    pub(super) fn give_back(&mut self, now: At, calls: Vec<SoundCall>) {
        for call in &calls {
            self.done.remove(&call.key);
        }
        self.heard = None;
        self.wanted.extend(calls);
        self.rests = now + HOLD;
    }
}

#[cfg(test)]
#[path = "floor_tests.rs"]
mod tests;
