//! Which answers of agents the Human has read.

use eframe::egui::Context;
use murmur_core::Recipient;
use murmur_proto::{Event, InboxItem, Waiting};

use super::{Mark, key_of};
use crate::app::{App, View};

impl App {
    pub(crate) fn mark_read(&mut self, ctx: &Context, entries: &[InboxItem], asked: bool) {
        let mut marks: Vec<Mark> = Vec::new();
        for entry in entries {
            let key = key_of(entry);
            let Some(id) = key.1 else { continue };
            self.inbox.read.insert(key.clone());
            self.inbox.tried.insert(key);
            match marks.iter_mut().find(|mark| mark.room == entry.room) {
                Some(mark) => mark.answers.push(id),
                None => marks.push(Mark {
                    room: entry.room.clone(),
                    answers: vec![id],
                    asked,
                }),
            }
        }
        self.inbox.marks.extend(marks);
        self.sort_inbox(ctx);
        ctx.request_repaint();
    }

    /// Its chat is on screen, and has the answer.
    fn note_router_read(&mut self, ctx: &Context) {
        let new = self.inbox.new_answers();
        let is_shown = |entry: &&InboxItem| {
            entry.is_of_router()
                && !self.inbox.tried.contains(&key_of(entry))
                && key_of(entry).1.is_some_and(|id| self.router.talk.has(id))
        };
        let seen: Vec<_> = new.iter().filter(is_shown).cloned().collect();
        if !seen.is_empty() {
            self.mark_read(ctx, &seen, false);
        }
    }

    /// An answer is read once its conversation, or its agent's work, is on
    /// screen.
    pub(crate) fn note_read(&mut self, ctx: &Context) {
        let is_there = self.model.is_online() && self.model.status.is_some();
        if is_there && self.view == View::Router && self.has_view() {
            self.note_router_read(ctx);
        }
        let shown: Vec<_> = match self.herdr.is_open {
            true => {
                let panes = self.herdr.feeds.on_screen.iter().cloned();
                let panes = panes.map(Recipient::Agent);
                panes.chain(self.opened_with()).collect()
            }
            false => self.opened_with().into_iter().collect(),
        };
        if !is_there || shown.is_empty() {
            return;
        }
        if self.view == View::Messages && !self.model.history.loaded {
            return;
        }
        let new = self.inbox.new_answers();
        let is_shown = |entry: &&InboxItem| {
            self.is_here(&entry.room)
                && !self.inbox.tried.contains(&key_of(entry))
                && answerer(self, entry).is_some_and(|(agent, group)| {
                    shown.contains(&agent) || group.is_some_and(|group| shown.contains(&group))
                })
        };
        let seen: Vec<_> = new.iter().filter(is_shown).cloned().collect();
        if !seen.is_empty() {
            self.mark_read(ctx, &seen, false);
        }
    }
}

/// Who answered the Human, and the group if the message went to one.
pub fn answerer(app: &App, entry: &InboxItem) -> Option<(Recipient, Option<Recipient>)> {
    let Waiting::Answer { item } = &entry.what else {
        return None;
    };
    let Event::Answer(answer) = &item.event else {
        return None;
    };
    let agent = app.names_in(&entry.room).asker(item, &answer.from);
    let group = answer.group.clone().map(Recipient::Group);
    Some((Recipient::Agent(agent), group))
}
