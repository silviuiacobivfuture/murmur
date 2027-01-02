//! What an agent does, read for its chat. There it stands between the messages, so it is
//! kept apart from the view of the work, which can show another agent.

use std::time::Instant;

use eframe::egui::Context;
use murmur_core::{Address, Recipient};
use murmur_proto::Event;

use super::Work;
use crate::app::{App, View};

impl App {
    /// Puts the work of the chat in the place of the other one, and back. In between, both
    /// use the same functions.
    pub(crate) fn swap_chat_work(&mut self) {
        std::mem::swap(&mut self.work, &mut self.talk.work);
    }

    pub(crate) fn with_chat<R>(&mut self, act: impl FnOnce(&mut Self) -> R) -> R {
        self.swap_chat_work();
        let result = act(self);
        self.swap_chat_work();
        result
    }

    /// The agent of the open chat, if its work can be read.
    pub(super) fn chat_agent(&self) -> Option<Address> {
        match &self.talk.selected {
            Some(Recipient::Agent(who)) if self.view == View::Messages => {
                self.may_read(who).then(|| who.clone())
            }
            _ => None,
        }
    }

    /// The chat is about this agent from now on. Returns whether it still asked about the
    /// one before.
    fn turn_chat(&mut self, who: &Address) -> bool {
        if self.talk.work.who.as_ref() == Some(who) {
            return false;
        }
        let had_poll = self.with_chat(Self::stop_asking);
        self.talk.work = Work {
            who: Some(who.clone()),
            version: self.talk.work.version + 1,
            ..Work::default()
        };
        had_poll
    }

    /// Reads for the open chat, which waits for news. Returns whether there is one.
    pub(super) fn tend_chat(&mut self, ctx: &Context, is_seen: bool) -> bool {
        let Some(who) = self.chat_agent().filter(|_| is_seen) else {
            if self.with_chat(Self::stop_asking) {
                self.link.control.work.skip();
            }
            return false;
        };
        // Only one waits for news at a time.
        if self.turn_chat(&who) | self.stop_asking() {
            self.link.control.work.skip();
        }
        self.link.control.work.show(true);
        self.with_chat(|app| app.follow_work(ctx, &who));
        true
    }

    /// The same beside the panes of the layout herdr, of which one waits for news already.
    pub(super) fn glance_chat(&mut self, ctx: &Context, who: Option<&Address>, now: Instant) {
        let Some(who) = who else {
            self.with_chat(Self::stop_asking);
            return;
        };
        self.turn_chat(who);
        let due = self.herdr.feeds.chat_due.filter(|due| *due > now);
        self.with_chat(|app| {
            app.follow_subagents(ctx, who);
            if due.is_none() && app.work.poll.is_none() {
                app.look_once(who);
            }
        });
        let next = due.unwrap_or(now + super::panes::BUSY_EVERY);
        self.herdr.feeds.chat_due = Some(next);
        ctx.request_repaint_after(next - now);
    }

    /// Whether the agent stands still until the Human answers what Claude Code asks.
    pub(crate) fn asks_now(&self, who: &Address) -> bool {
        let status = self.model.status.iter();
        let mut open = status.flat_map(|status| &status.dialogs);
        open.any(|item| match &item.event {
            Event::Dialog(dialog) => self.model.names.asker(item, &dialog.from) == *who,
            _ => false,
        })
    }
}
