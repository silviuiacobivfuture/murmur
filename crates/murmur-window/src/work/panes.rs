//! Reads what the agents in the panes of the layout herdr do. Each agent is read
//! once, however many panes show it. Only the pane with the focus waits for news.
//! The others are asked one after the other, so six panes need no more
//! connections than one: a machine serves only a few readers.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use eframe::egui::Context;
use murmur_core::Address;
use murmur_proto::At;

use super::{Work, reading::Asked, track::Part};
use crate::{
    app::{App, View},
    names::Renames,
};

pub(super) const BUSY_EVERY: Duration = Duration::from_secs(4);
const QUIET_EVERY: Duration = Duration::from_secs(15);
/// The focus may only be passing by.
const PASSING: Duration = Duration::from_millis(120);

struct Feed {
    work: Work,
    /// When it is asked again without the focus.
    due: Instant,
    /// What decides whether it can be read, as of the last question.
    sign: String,
}

#[derive(Default)]
pub struct Feeds {
    all: HashMap<Address, Feed>,
    /// Who has the focus, and since when.
    first: Option<(Address, Instant)>,
    /// Who can be seen.
    pub on_screen: Vec<Address>,
    /// Whether the view of the work waits for news, and else when it asks again.
    waits: bool,
    due: Option<Instant>,
    /// When the open chat asks again.
    pub(super) chat_due: Option<Instant>,
}

impl Feeds {
    pub(super) fn entries(&self) -> usize {
        self.all.values().map(|feed| feed.work.entries()).sum()
    }

    pub(super) fn renamed(&mut self, renames: &Renames) {
        for (who, mut feed) in std::mem::take(&mut self.all) {
            let who = renames.address(&who);
            feed.work.who = Some(who.clone());
            feed.work.version += 1;
            self.all.insert(who, feed);
        }
        if let Some((who, _)) = &mut self.first {
            *who = renames.address(who);
        }
    }
}

impl App {
    /// Does something with the work of an agent in place of the one that the
    /// other layout shows, so that both use the same functions.
    pub(crate) fn with_feed<R>(
        &mut self,
        who: &Address,
        act: impl FnOnce(&mut Self) -> R,
    ) -> Option<R> {
        let feed = self.herdr.feeds.all.get_mut(who)?;
        std::mem::swap(&mut self.work, &mut feed.work);
        let result = act(self);
        match self.herdr.feeds.all.get_mut(who) {
            Some(feed) => std::mem::swap(&mut self.work, &mut feed.work),
            // It was forgotten meanwhile.
            None => self.work = Work::default(),
        }
        Some(result)
    }

    /// Runs in every frame of the layout before it is drawn: starts and ends the
    /// reading.
    pub(super) fn tend_panes(&mut self, ctx: &Context) {
        self.guard_work();
        let now = Instant::now();
        let is_hidden = ctx.input(|input| input.viewport().visible() == Some(false));
        let is_seen = self.model.status.is_some() && !is_hidden;
        let mut panes = Vec::new();
        for pane in self.visible_panes() {
            if let Some(who) = self.who_in(&pane).filter(|_| is_seen)
                && !panes.contains(&who)
            {
                panes.push(who);
            }
        }
        // What is covered was not read.
        let is_covered = self.herdr.is_covered();
        self.herdr.feeds.on_screen = if is_covered {
            Vec::new()
        } else {
            panes.clone()
        };
        if is_seen {
            // What no pane shows is not kept.
            let arranged = self.arranged();
            let feeds = &mut self.herdr.feeds.all;
            feeds.retain(|who, _| arranged.contains(who));
        }
        for who in &panes {
            let new = || Feed {
                work: Work {
                    who: Some(who.clone()),
                    ..Work::default()
                },
                due: now,
                sign: String::new(),
            };
            let feeds = &mut self.herdr.feeds.all;
            feeds.entry(who.clone()).or_insert_with(new);
        }
        panes.retain(|who| self.may_read(who));
        let viewed = self.viewed_work(is_seen && !is_covered);
        let chat = self.chat_agent();
        let chat = chat.filter(|_| is_seen && !is_covered && self.has_view());
        if panes.is_empty() && viewed.is_none() && chat.is_none() {
            self.glance_chat(ctx, None, now);
            self.leave_work();
            return self.rest_feeds();
        }
        self.link.control.work.show(true);
        let focused = self.pane_now().and_then(|pane| self.who_in(&pane));
        let focused = focused.filter(|who| panes.contains(who));
        self.follow_first(ctx, focused.as_ref(), now);
        self.go_round(ctx, &panes, focused.as_ref(), now);
        self.follow_viewed(ctx, viewed, now);
        self.glance_chat(ctx, chat.as_ref(), now);
    }

    /// Whose work the open view shows, if that can be read.
    fn viewed_work(&self, is_seen: bool) -> Option<Address> {
        let who = self.work.who.clone();
        who.filter(|who| {
            is_seen && self.has_view() && self.view == View::Work && self.may_read(who)
        })
    }

    /// Reads for the view of the work, which waits for news only with the focus.
    fn follow_viewed(&mut self, ctx: &Context, viewed: Option<Address>, now: Instant) {
        let has_focus = !self.types_beside();
        if let Some(poll) = self.work.poll.filter(|_| viewed.is_none() || !has_focus)
            && self.herdr.feeds.waits
        {
            self.work.poll = None;
            self.work.asked.remove(&poll);
            self.link.control.work.skip();
        }
        self.herdr.feeds.waits = has_focus && viewed.is_some();
        let Some(who) = viewed else { return };
        if has_focus {
            self.follow_work(ctx, &who);
        } else {
            self.follow_subagents(ctx, &who);
            let due = self.herdr.feeds.due.filter(|due| *due > now);
            if let Some(due) = due {
                ctx.request_repaint_after(due - now);
            } else if self.work.poll.is_none() {
                self.herdr.feeds.due = Some(now + BUSY_EVERY);
                self.look_once(&who);
            }
        }
        self.follow_talks(ctx);
    }

    /// Everybody who has a pane in the shown workspace, in any tab.
    fn arranged(&mut self) -> Vec<Address> {
        let tabs = self.space().tabs.iter();
        let panes: Vec<_> = tabs
            .flat_map(|tab| tab.root.panes().into_iter().cloned())
            .collect();
        panes.iter().filter_map(|pane| self.who_in(pane)).collect()
    }

    /// Ends what runs. What was read stays until it is forgotten.
    fn rest_feeds(&mut self) {
        self.herdr.feeds.first = None;
        let all: Vec<_> = self.herdr.feeds.all.keys().cloned().collect();
        for who in all {
            self.with_feed(&who, Self::leave_work);
        }
        self.link.control.work.show(false);
    }

    /// The pane with the focus waits for news.
    fn follow_first(&mut self, ctx: &Context, focused: Option<&Address>, now: Instant) {
        let feeds = &mut self.herdr.feeds;
        let is_same = feeds.first.as_ref().map(|(who, _)| who) == focused;
        if !is_same {
            if let Some((left, _)) = feeds.first.take()
                && let Some(feed) = feeds.all.get_mut(&left)
                && let Some(poll) = feed.work.poll.take()
            {
                // An answer that still comes is not wanted any more.
                feed.work.asked.remove(&poll);
                if feed.work.track(&None).is_none_or(|t| !t.is_loaded) {
                    feed.due = now;
                }
                self.link.control.work.skip();
            }
            feeds.first = focused.map(|who| (who.clone(), now));
        }
        let Some((who, since)) = self.herdr.feeds.first.clone() else {
            return;
        };
        match PASSING.checked_sub(now.duration_since(since)) {
            Some(left) => ctx.request_repaint_after(left),
            None => {
                self.with_feed(&who, |app| app.follow_work(ctx, &who));
            }
        }
    }

    /// Asks the other visible panes in turn, and about the subagents that are
    /// open in them.
    fn go_round(
        &mut self,
        ctx: &Context,
        panes: &[Address],
        focused: Option<&Address>,
        now: Instant,
    ) {
        let others: Vec<_> = panes.iter().filter(|who| Some(*who) != focused).collect();
        for who in &others {
            let sign = self.work_sign(who);
            if let Some(feed) = self.herdr.feeds.all.get_mut(*who)
                && feed.sign != sign
            {
                (feed.sign, feed.due) = (sign, now);
            }
            self.with_feed(who, |app| app.follow_subagents(ctx, who));
        }
        let feeds = &self.herdr.feeds.all;
        let is_asking = others
            .iter()
            .any(|who| feeds.get(*who).is_some_and(|f| f.work.poll.is_some()));
        let next = others
            .iter()
            .filter_map(|who| Some((feeds.get(*who)?.due, *who)))
            .min_by_key(|(due, _)| *due);
        let Some((due, who)) = next.filter(|_| !is_asking) else {
            return;
        };
        if due > now {
            return ctx.request_repaint_after(due - now);
        }
        let every = if self.is_working(who) {
            BUSY_EVERY
        } else {
            QUIET_EVERY
        };
        if let Some(feed) = self.herdr.feeds.all.get_mut(who) {
            feed.due = now + every;
        }
        self.with_feed(who, |app| app.look_once(who));
        ctx.request_repaint();
    }

    /// Asks what is new without waiting for it.
    pub(super) fn look_once(&mut self, who: &Address) {
        let Some(track) = self.work.track(&None) else {
            return;
        };
        if self.is_stuck(track, who) {
            return;
        }
        let since = track.newer.clone().filter(|_| track.is_loaded);
        let (at, part) = match since {
            Some(newer) => (At::After(newer), Part::After),
            None => (At::Newest, Part::Newest),
        };
        let asked = Asked::Follow {
            part,
            count: track.pieces.len(),
            began: Instant::now(),
        };
        self.work.poll = self.ask_work(&None, at, 0, asked);
    }

    /// Whose question this is the answer to, among the panes.
    pub(super) fn asked_by(&self, id: u64) -> Option<Address> {
        let mut feeds = self.herdr.feeds.all.iter();
        let found = feeds.find(|(_, feed)| feed.work.asked.contains_key(&id));
        found.map(|(who, _)| who.clone())
    }

    /// How much of the work of an agent can be seen at once.
    pub(crate) fn feed_height(&self, who: &Address) -> f32 {
        let feed = self.herdr.feeds.all.get(who);
        feed.map_or(0.0, |feed| feed.work.list.view())
    }

    pub(crate) fn scroll_feed(&mut self, who: &Address, by: f32) {
        if let Some(feed) = self.herdr.feeds.all.get_mut(who) {
            feed.work.list.scroll_by(by);
        }
    }
}
