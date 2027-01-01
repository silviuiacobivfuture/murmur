//! What can be done with a message: answer it, copy it, take it back, change it
//! while it waits, and send it again when it failed.

use murmur_core::{Address, Recipient};
use murmur_proto::{Delivery, EntryId, MessageAsk, Request, Sender, SubagentAsk};

use super::talk::{Draft, Edit};
use crate::{
    action::Action,
    app::App,
    look::{self, Look},
    text,
    threads::{Copy, Entry},
};

/// What the Human asked for on a message, besides reading it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way {
    Reply,
    Copy,
    Edit,
    TakeBack,
    Again,
    /// To the agent, which passes it on to its subagent.
    Through,
}

fn is_own(entry: &Entry) -> bool {
    entry.item.other_human.is_none()
        && entry
            .message()
            .is_some_and(|message| message.from == Sender::User)
}

fn copies(entry: &Entry, is_meant: impl Fn(&Copy) -> bool) -> Vec<EntryId> {
    let own = entry.copies.iter().filter(|_| is_own(entry));
    let meant = own.filter(|copy| is_meant(copy));
    meant.map(|copy| copy.id).collect()
}

/// Those that no agent has yet.
pub fn waiting(entry: &Entry) -> Vec<EntryId> {
    let waits = |copy: &Copy| copy.state.is_some_and(|state| !state.is_final()) && !copy.taken;
    copies(entry, waits)
}

/// Those that can be sent again. A removed agent would not get them.
pub fn failed(app: &App, entry: &Entry) -> Vec<EntryId> {
    copies(entry, |copy| {
        let has_failed = matches!(copy.state, Some(Delivery::Expired | Delivery::Rejected));
        (copy.taken || has_failed) && is_there(app, copy)
    })
}

fn is_there(app: &App, copy: &Copy) -> bool {
    !app.model.is_gone(&Recipient::Agent(copy.to.clone()))
}

/// Those that can get other words.
fn open_to_change(app: &App, entry: &Entry) -> Vec<EntryId> {
    let waits = waiting(entry);
    if waits.is_empty() {
        return failed(app, entry);
    }
    let gone = entry.copies.iter().filter(|copy| !is_there(app, copy));
    let gone: Vec<_> = gone.map(|copy| copy.id).collect();
    waits.into_iter().filter(|id| !gone.contains(id)).collect()
}

/// Whether a text for a subagent that ended can go through its agent.
pub fn through(app: &App, entry: &Entry) -> Option<Address> {
    let subagent = entry.subagent.as_ref().filter(|one| !one.id.is_empty())?;
    let copy = entry.copies.first()?;
    let is_late = copy.state == Some(Delivery::Expired) && !copy.taken && is_own(entry);
    let is_there = app.model.agent(&copy.to).is_some() && !subagent.id.is_empty();
    (is_late && is_there).then(|| copy.to.clone())
}

/// How far one copy got, in words, and what that means.
pub fn mark(app: &App, entry: &Entry, copy: &Copy) -> Option<(Look, &'static str)> {
    if copy.taken {
        return Some((look::taken(), look::ABOUT_TAKEN));
    }
    let state = copy.state?;
    if entry.subagent.is_some() {
        return Some(look::aside(state));
    }
    if state == Delivery::Delivered && app.model.sorted.answered.contains(&copy.id) {
        return Some((look::answered(), "The agent answered it"));
    }
    if state == Delivery::Rejected && app.model.was_removed_before(copy.id, &copy.to) {
        return Some((look::delivery(state), look::ABOUT_REMOVED));
    }
    Some(app.model.delivery(state, &copy.to))
}

/// Those that stand below a message in words, because something is open there.
pub fn open(app: &App, entry: &Entry) -> Vec<Way> {
    if through(app, entry).is_some() {
        return vec![Way::Through];
    }
    let is_aside = entry.subagent.is_some();
    let is_fixed = open_to_change(app, entry).is_empty();
    match (waiting(entry).is_empty(), failed(app, entry).is_empty()) {
        (false, _) if is_aside || is_fixed => vec![Way::TakeBack],
        (false, _) => vec![Way::Edit, Way::TakeBack],
        (true, false) if !is_aside => vec![Way::Edit, Way::Again],
        _ => Vec::new(),
    }
}

/// Whether the keyboard can do this with a message.
pub fn fits(app: &App, entry: &Entry, way: Way) -> bool {
    match way {
        Way::Copy => entry
            .message()
            .is_some_and(|message| !message.text.trim().is_empty()),
        Way::Edit => entry.subagent.is_none() && !open_to_change(app, entry).is_empty(),
        _ => true,
    }
}

impl App {
    pub(crate) fn go_way(&mut self, with: &Recipient, entry: &Entry, way: Way) {
        let Some(message) = entry.message() else {
            return;
        };
        let id = entry.id();
        match way {
            Way::Reply => {
                let start = match text::plain_line(&message.text, 80) {
                    start if start.is_empty() => {
                        text::plural(message.attachments.len() as u64, "file", "files")
                    }
                    start => start,
                };
                self.talk.stop_edit(with);
                let draft = self.talk.drafts.entry(with.clone()).or_default();
                draft.reply = Some((id, start));
                self.talk.focus = true;
            }
            Way::Copy => {
                self.talk.copy = Some(text::clean(&message.text));
                self.notices.done("Copied the message".into(), None);
            }
            Way::Edit => {
                let messages = open_to_change(self, entry);
                let edit = Edit {
                    messages,
                    before: String::new(),
                    files: message.attachments.len(),
                };
                self.talk.edit(with, message.text.clone(), edit);
            }
            Way::TakeBack => {
                let messages = waiting(entry);
                let ask = MessageAsk::TakeBack { messages };
                self.act(Action::TakeBack(id), Request::Messages(ask));
            }
            Way::Again => {
                let ask = MessageAsk::Again {
                    messages: failed(self, entry),
                    text: None,
                };
                self.act(Action::Again(id), Request::Messages(ask));
            }
            Way::Through => {
                let (Some(agent), Some(subagent)) = (through(self, entry), &entry.subagent) else {
                    return;
                };
                let ask = SubagentAsk::Tell {
                    agent: agent.clone(),
                    subagent: subagent.id.clone(),
                    text: message.text.clone(),
                    through: true,
                };
                self.act(Action::Through(id, agent), Request::Subagents(ask));
            }
        }
    }

    /// Whether something is done with a message right now.
    pub(crate) fn is_busy_with(&self, id: EntryId) -> bool {
        self.is_pending(|action| match action {
            Action::TakeBack(of) | Action::Again(of) | Action::Through(of, _) => *of == id,
            _ => false,
        })
    }

    /// Sends the other words of a message.
    pub(crate) fn send_changed(&mut self, with: &Recipient, draft: &mut Draft) {
        let Some(edit) = &draft.edit else { return };
        let ask = MessageAsk::Again {
            messages: edit.messages.clone(),
            text: Some(draft.text.trim_end().to_owned()),
        };
        draft.sending = self.act(Action::Reword(with.clone()), Request::Messages(ask));
    }
}
