//! Takes the answers to what `reading` asked for.

use std::time::{Duration, Instant};

use eframe::egui::Context;
use murmur_proto::{BlockText, Failure, Item, Reply, WorkPage, WorkState};

use super::{
    Tab, Work,
    reading::Asked,
    track::{Id, Part, Stuck},
};
use crate::{app::App, control};

const PAUSE: Duration = Duration::from_millis(300);
/// After an answer that came early and said nothing.
const LONG_PAUSE: Duration = Duration::from_secs(3);
const EARLY: Duration = Duration::from_millis(1_500);
const RETRY: Duration = Duration::from_secs(8);

impl App {
    /// Returns the answer if it belongs to somebody else.
    pub(crate) fn work_answered(
        &mut self,
        ctx: &Context,
        id: u64,
        result: Result<Reply, Failure>,
    ) -> Option<Result<Reply, Failure>> {
        if let Some(who) = self.asked_by(id) {
            let answer = |app: &mut Self| app.work_answered(ctx, id, result);
            return self.with_feed(&who, answer).flatten();
        }
        if self.talk.work.asked.contains_key(&id) {
            return self.with_chat(|app| app.work_answered(ctx, id, result));
        }
        let Some(asked) = self.work.asked.remove(&id) else {
            return self.others_answered(ctx, id, result);
        };
        self.work.version += 1;
        match asked {
            Asked::Talks { is_older, seen } => self.talks_answered(ctx, is_older, seen, result),
            Asked::Block { track, piece } => self.block_answered(&track, &piece, result),
            Asked::Follow { part, count, began } => {
                self.work.poll = None;
                self.page_answered(ctx, &None, part, result);
                let now = self.work.track_mut(&None).pieces.len();
                let is_idle = now == count && began.elapsed() < EARLY;
                let pause = if is_idle { LONG_PAUSE } else { PAUSE };
                self.work.next = Some(Instant::now() + pause);
                ctx.request_repaint_after(pause);
            }
            Asked::News { track } => {
                self.page_answered(ctx, &track, Part::After, result);
            }
            Asked::Load { track, part } => {
                let known = self.work.track_mut(&track);
                known.is_busy = false;
                let count = known.pieces.len();
                let came = self.page_answered(ctx, &track, part, result);
                let known = self.work.track_mut(&track);
                // A page can be empty although there is more, since a machine
                // reads only so much at once.
                if came && known.is_loaded && known.pieces.len() == count {
                    self.load_work(&track);
                }
            }
            Asked::Again { track } => match result.map(page) {
                Ok(page) => self.work.track_mut(&track).name_subagents(&page.entries),
                Err(failure) => {
                    let title = "The subagent was not found".into();
                    self.notices.problem(title, failure);
                }
            },
        }
        None
    }

    /// Returns whether it was a page.
    fn page_answered(
        &mut self,
        ctx: &Context,
        id: &Id,
        part: Part,
        result: Result<Reply, Failure>,
    ) -> bool {
        match result {
            Ok(reply) => {
                self.work.absorb(id, page(reply), part);
                true
            }
            Err(failure) => {
                if failure.code == control::LOCKED {
                    self.model.unlocked = false;
                }
                let who = self.work.who.as_ref();
                let sign = who.map(|who| self.work_sign(who));
                self.work.track_mut(id).stuck = Some(Stuck {
                    failure,
                    until: Instant::now() + RETRY,
                    sign: sign.unwrap_or_default(),
                });
                ctx.request_repaint_after(RETRY);
                false
            }
        }
    }

    fn block_answered(&mut self, id: &Id, key: &str, result: Result<Reply, Failure>) {
        let Some(piece) = self.work.track_mut(id).piece(key) else {
            return;
        };
        piece.is_busy = false;
        match result {
            Ok(Reply::Block(BlockText {
                text,
                next,
                state: WorkState::Ok,
            })) => piece.grow(&text, next),
            Ok(_) => piece.broken = Some("the transcript was replaced".into()),
            Err(failure) => piece.broken = Some(failure.message),
        }
        self.work.list.hold();
    }

    fn talks_answered(
        &mut self,
        ctx: &Context,
        is_older: bool,
        seen: u64,
        result: Result<Reply, Failure>,
    ) {
        let work = &mut self.work;
        work.talks.is_loading = false;
        match result {
            Ok(reply) => {
                let was_loaded = work.talks.is_loaded;
                let names = &self.model.names;
                let fresh = work.talks.absorb(items(reply), is_older, names);
                if !is_older {
                    work.talks.seen = Some(seen);
                    let is_reading = !work.list.is_at_end();
                    if was_loaded && is_reading && work.tab == Tab::With {
                        work.fresh += fresh;
                        work.shown += fresh;
                    }
                }
                work.talks.failure = None;
            }
            Err(failure) => {
                work.talks.failure = Some((failure, Instant::now() + RETRY));
                ctx.request_repaint_after(RETRY);
            }
        }
    }
}

impl Work {
    fn absorb(&mut self, id: &Id, page: WorkPage, part: Part) {
        let is_at_end = self.list.is_at_end();
        let is_shown = id.is_none() && self.tab == Tab::Work;
        let track = self.track_mut(id);
        let added = track.absorb(page, part);
        if part != Part::After {
            return;
        }
        if is_at_end {
            track.drop_oldest();
            return;
        }
        if is_shown {
            self.fresh += added.lines;
        }
        // Otherwise what is being read would leave the list at the top.
        self.shown += added.entries;
    }
}

/// Another answer than a page would be a fault of the daemon.
fn page(reply: Reply) -> WorkPage {
    match reply {
        Reply::Work(page) => page,
        _ => WorkPage::default(),
    }
}

fn items(reply: Reply) -> Vec<Item> {
    match reply {
        Reply::Items { items } => items,
        _ => Vec::new(),
    }
}
