//! Asks for the work of an agent while somebody looks at it, and takes the
//! answers.

use std::time::{Duration, Instant};

use eframe::egui::Context;
use murmur_core::Address;
use murmur_proto::{At, BlockAsk, Request, WORK_WAIT_MILLIS, WorkAsk};

use super::{
    Tab, talks,
    track::{Id, Part, Track},
};
use crate::{app::App, control};

/// How long to wait for news with a PIN. Such a connection cannot be closed
/// without giving the PIN again, so it must soon be free by itself.
const UNLOCKED_WAIT: u32 = 2_000;
/// Subagents that are open are asked this often.
const ROUND: Duration = Duration::from_secs(4);
/// Problems that do not go away by asking again.
const LASTING: [&str; 7] = [
    "work.pin_needed",
    "work.outdated",
    "work.missing",
    "work.away",
    "agent.unknown",
    control::LOCKED,
    control::NEEDS_LOGIN[0],
];

pub(super) enum Asked {
    /// The newest, or what came since. Counts what was there.
    Follow {
        part: Part,
        count: usize,
        began: Instant,
    },
    /// The start of a transcript, or what came before.
    Load {
        track: Id,
        part: Part,
    },
    /// News of a subagent.
    News {
        track: Id,
    },
    /// The lines of a tool again, which may name its subagent by now.
    Again {
        track: Id,
    },
    Block {
        track: Id,
        piece: String,
    },
    Talks {
        is_older: bool,
        seen: u64,
    },
}

impl Asked {
    pub(super) fn is_talks(&self) -> bool {
        matches!(self, Self::Talks { .. })
    }
}

impl App {
    /// Everything that could change whether the work can be read.
    pub(super) fn work_sign(&self, who: &Address) -> String {
        let pin = self.model.status.as_ref().is_some_and(|s| s.pin_set);
        let found = self.model.agent(who).map(|(machine, agent)| {
            let version = machine.facts.as_ref().map(|facts| facts.version.as_str());
            (machine.online, agent.status, version)
        });
        // Counts the logins of this window, so that it tries again after one.
        format!("{pin} {} {found:?}", self.model.logins)
    }

    pub(super) fn is_stuck(&self, track: &Track, who: &Address) -> bool {
        track.stuck.as_ref().is_some_and(|stuck| {
            match LASTING.contains(&stuck.failure.code.as_str()) {
                true => stuck.sign == self.work_sign(who),
                false => Instant::now() < stuck.until,
            }
        })
    }

    pub(super) fn ask_work(
        &mut self,
        track: &Id,
        at: At,
        wait_ms: u32,
        asked: Asked,
    ) -> Option<u64> {
        let agent = self.work.who.clone()?;
        let id = self.link.ask(Request::Work(WorkAsk {
            agent,
            subagent: track.clone(),
            at,
            wait_ms,
        }))?;
        self.work.asked.insert(id, asked);
        Some(id)
    }

    /// One question for news after the other, and what open subagents need.
    pub(super) fn follow_work(&mut self, ctx: &Context, who: &Address) {
        let now = Instant::now();
        let is_due = self.work.next.is_none_or(|next| next <= now);
        let Some(track) = self.work.track(&None) else {
            return;
        };
        if self.work.poll.is_none() && is_due && !self.is_stuck(track, who) {
            let since = track.newer.clone().filter(|_| track.is_loaded);
            let (at, part, wait) = match since {
                Some(newer) => (At::After(newer), Part::After, self.wait_for_news()),
                None => (At::Newest, Part::Newest, 0),
            };
            let asked = Asked::Follow {
                part,
                count: track.pieces.len(),
                began: now,
            };
            self.work.poll = self.ask_work(&None, at, wait, asked);
        }
        self.follow_subagents(ctx, who);
    }

    fn wait_for_news(&self) -> u32 {
        match self.model.unlocked {
            true => UNLOCKED_WAIT,
            false => WORK_WAIT_MILLIS,
        }
    }

    /// Only those whose steps are in the list, one at a time.
    pub(super) fn follow_subagents(&mut self, ctx: &Context, who: &Address) {
        for id in self.work.list.subagents().to_vec() {
            let id = Some(id);
            let Some(track) = self.work.track(&id) else {
                self.load_work(&id);
                continue;
            };
            if track.is_busy || self.is_stuck(track, who) {
                continue;
            }
            if !track.is_loaded {
                self.load_work(&id);
                continue;
            }
            let is_due = track.asked.is_none_or(|asked| asked.elapsed() >= ROUND);
            let is_free = |asked: &Asked| !matches!(asked, Asked::News { .. });
            if let Some(newer) = track.newer.clone()
                && is_due
                && self.work.asked.values().all(is_free)
            {
                let asked = Asked::News { track: id.clone() };
                self.ask_work(&id, At::After(newer), 0, asked);
                self.work.track_mut(&id).asked = Some(Instant::now());
            }
            ctx.request_repaint_after(ROUND);
        }
    }

    /// Loads the start of a transcript, or what came before.
    pub(crate) fn load_work(&mut self, id: &Id) {
        let may = self.work.who.as_ref().is_some_and(|who| self.may_read(who));
        let known = self.work.track(id);
        if !may || known.is_some_and(|track| track.is_busy) {
            return;
        }
        let (at, part) = match known.filter(|track| track.is_loaded) {
            None => (At::Newest, Part::Newest),
            Some(track) => match track.older.clone() {
                Some(older) => (At::Before(older), Part::Before),
                None => return,
            },
        };
        let track = id.clone();
        let asked = self.ask_work(id, at, 0, Asked::Load { track, part });
        self.work.track_mut(id).is_busy = asked.is_some();
    }

    /// Forgets a failure, so that it is tried again at once.
    pub(crate) fn retry_work(&mut self, id: &Id) {
        self.work.track_mut(id).stuck = None;
        self.work.next = None;
    }

    /// A subagent gets its ID a moment after the use of the tool was written
    /// down. Reading from there again tells it.
    pub(crate) fn look_again(&mut self, id: &Id, step: &str) {
        let track = self.work.track_mut(id);
        let Some(step) = track.step(step) else {
            return;
        };
        if let Some(subagent) = track.subagent_of(step).cloned() {
            let subagent = Some(subagent);
            let new = Track::new(subagent.clone());
            self.work.tracks.insert(subagent, new);
            return;
        }
        if let Some(tool) = step.tool {
            let at = At::After(track.pieces[tool].entry.cursor.clone());
            self.ask_work(id, at, 0, Asked::Again { track: id.clone() });
        }
    }

    /// Gets more of a long text.
    pub(crate) fn load_block(&mut self, id: &Id, key: &str) {
        let Some(agent) = self.work.who.clone() else {
            return;
        };
        let Some(piece) = self.work.track_mut(id).piece(key) else {
            return;
        };
        if piece.is_busy {
            return;
        }
        piece.is_busy = true;
        piece.broken = None;
        let request = Request::Block(BlockAsk {
            agent,
            subagent: id.clone(),
            cursor: piece.entry.cursor.clone(),
            block: piece.entry.block,
            offset: piece.next,
        });
        let asked = self.link.ask(request);
        match asked {
            Some(asked) => {
                let (track, piece) = (id.clone(), key.to_owned());
                self.work.asked.insert(asked, Asked::Block { track, piece });
            }
            None => piece.is_busy = false,
        }
    }

    /// Loads the newest messages again whenever the history has changed.
    pub(super) fn follow_talks(&mut self, ctx: &Context) {
        let talks = &self.work.talks;
        let version = self.model.history.version;
        if self.work.tab != Tab::With || talks.is_loading || talks.seen == Some(version) {
            return;
        }
        if let Some((_, until)) = talks.failure
            && let Some(left) = until.checked_duration_since(Instant::now())
        {
            return ctx.request_repaint_after(left);
        }
        self.load_talks(false);
    }

    pub(crate) fn load_talks(&mut self, is_older: bool) {
        let talks = &self.work.talks;
        let has_older = talks.is_loaded && !talks.is_complete && talks.failure.is_none();
        if talks.is_loading || !self.model.is_online() || (is_older && !has_older) {
            return;
        }
        let oldest = talks.oldest().filter(|_| is_older);
        let request = Request::History {
            before: oldest,
            limit: talks::PAGE,
            with: self.work.who.clone(),
        };
        let seen = self.model.history.version;
        if let Some(id) = self.link.ask(request) {
            let asked = Asked::Talks { is_older, seen };
            self.work.asked.insert(id, asked);
            self.work.talks.is_loading = true;
        }
    }
}
