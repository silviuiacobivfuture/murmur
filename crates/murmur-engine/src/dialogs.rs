//! What Claude Code asks its user, from the first entry to the last.

use std::collections::{BTreeMap, BTreeSet};

use murmur_core::{Label, MachineId, Timestamp};
use murmur_proto::{
    Ask, Choice, Closed, Dialog, DialogReply, EntryId, Event, Item, MAX_CHOICES, MAX_DETAIL,
    MAX_DIALOG, MAX_OFFERS, MAX_PICK, Pick, encode,
};

use crate::{DialogError, Engine, EngineError, members::Moment};

/// Open dialogs of one agent. A stuck one must not flood the Human.
const MAX_OPEN: usize = 20;

/// Derived from the log. `Engine::scan` begins with an empty one.
#[derive(Debug, Default)]
pub(crate) struct Dialogs {
    known: BTreeMap<EntryId, Known>,
}

#[derive(Debug, Default)]
struct Known {
    /// Only while it is open. An answer can arrive before it.
    open: Option<Open>,
    /// Those that fit, in the order in which they arrived here.
    answers: Vec<Said>,
    end: Option<Closed>,
}

#[derive(Debug)]
struct Open {
    dialog: Dialog,
    came: Came,
}

/// An answer.
#[derive(Debug)]
struct Said {
    id: EntryId,
    reply: DialogReply,
    came: Came,
}

/// When an entry was signed, and when it arrived here.
#[derive(Debug, Clone, Copy)]
struct Came {
    signed: Timestamp,
    received: u64,
}

/// Who notes an entry, and when.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Here {
    pub(crate) machine: MachineId,
    pub(crate) received: u64,
    /// The stored log is being read, by author and not as it arrived.
    pub(crate) is_reading: bool,
}

impl Dialogs {
    /// Notes an entry that counts. `is_own` says whether its author belongs to
    /// the Human of this machine; anything else has no effect here.
    ///
    /// - **Nobody can answer what was not asked.** Otherwise a stolen machine
    ///   could allow everything that is asked after it was removed. An answer is
    ///   signed later than its dialog, see `Engine::answer_dialog`. The machine
    ///   that asks decides, and nothing honest can arrive there earlier than its
    ///   own dialog. Elsewhere an answer may overtake it, and waits for it.
    /// - `DialogClosed` counts only from the machine that wrote the dialog.
    /// - Several answers can arrive. The asking machine takes the first valid one
    ///   it gets, and `Closed::Murmur` tells the others which one that was.
    pub(crate) fn learn(&mut self, at: Moment, event: &Event, is_own: bool, here: Here) {
        if !is_own {
            return;
        }
        let (signed, author, sequence) = at;
        let id = EntryId { author, sequence };
        let came = Came {
            signed,
            received: here.received,
        };
        match event {
            Event::Dialog(dialog) if check(&dialog.ask).is_ok() => {
                let known = self.known.entry(id).or_default();
                let open = Open {
                    dialog: dialog.clone(),
                    came,
                };
                let is_first = id.author == here.machine && !here.is_reading;
                known
                    .answers
                    .retain(|said| !is_first && open.takes(id, said, here));
                if known.end.is_none() {
                    known.open = Some(open);
                }
            }
            Event::DialogAnswer { dialog, reply } => {
                let known = self.known.entry(*dialog).or_default();
                let reply = reply.clone();
                let said = Said { id, reply, came };
                let open = known.open.as_ref();
                if known.end.is_none() && open.is_none_or(|open| open.takes(*dialog, &said, here)) {
                    known.answers.push(said);
                    if here.is_reading {
                        known.answers.sort_by_key(|said| said.came.received);
                    }
                }
            }
            Event::DialogClosed { dialog, how } if dialog.author == id.author => {
                let known = self.known.entry(*dialog).or_default();
                if may_follow(known.end, *how) {
                    *known = Known {
                        end: Some(*how),
                        ..Known::default()
                    };
                }
            }
            _ => {}
        }
    }

    /// Its entry was deleted, because it is old.
    pub(crate) fn forget(&mut self, id: EntryId) {
        self.known.remove(&id);
    }

    /// Open ones must not be deleted.
    pub(crate) fn is_open(&self, id: EntryId) -> bool {
        self.open_one(id).is_some()
    }

    fn open_one(&self, id: EntryId) -> Option<(&Open, &[Said])> {
        let known = self.known.get(&id)?;
        Some((known.open.as_ref()?, &known.answers))
    }

    fn open(&self) -> impl Iterator<Item = (EntryId, &Dialog, &[Said])> {
        self.known.iter().filter_map(|(id, known)| {
            let open = known.open.as_ref()?;
            Some((*id, &open.dialog, known.answers.as_slice()))
        })
    }
}

impl Open {
    /// Whether this can be an answer to it.
    fn takes(&self, id: EntryId, said: &Said, here: Here) -> bool {
        let is_later = said.came.signed > self.came.signed;
        // Its author can sign any time, but not choose when it arrives.
        let is_early = id.author == here.machine && said.came.received < self.came.received;
        is_later && !is_early && fits(&self.dialog.ask, &said.reply)
    }
}

/// The first end stays. Only the terminal can turn out to have been faster than
/// an answer that was already on its way to Claude.
fn may_follow(end: Option<Closed>, how: Closed) -> bool {
    match end {
        None => true,
        Some(Closed::Murmur(_)) => how == Closed::Terminal,
        Some(_) => false,
    }
}

/// Whether every screen can show all of it, and give an answer that is clear.
fn check(ask: &Ask) -> Result<(), DialogError> {
    let is_too_large = match ask {
        Ask::Questions(all) => {
            all.len() > MAX_CHOICES || all.iter().any(|one| one.options.len() > MAX_OFFERS)
        }
        Ask::Permission(permission) => permission.detail.len() > MAX_DETAIL,
    };
    if is_too_large || encode(ask).map_or(true, |bytes| bytes.len() > MAX_DIALOG) {
        return Err(DialogError::TooLarge);
    }
    let is_clear = match ask {
        Ask::Questions(all) => {
            // Claude Code names an answer by the text of its question.
            let texts: BTreeSet<_> = all.iter().map(|one| one.text.as_str()).collect();
            !all.is_empty() && texts.len() == all.len() && !texts.contains("")
        }
        Ask::Permission(permission) => !permission.tool.is_empty(),
    };
    is_clear.then_some(()).ok_or(DialogError::Invalid)
}

fn fits(ask: &Ask, reply: &DialogReply) -> bool {
    match (ask, reply) {
        (Ask::Questions(all), DialogReply::Picks(picks)) => {
            all.len() == picks.len() && all.iter().zip(picks).all(|(one, pick)| answers(one, pick))
        }
        (Ask::Permission(_), DialogReply::Allow(_)) => true,
        _ => false,
    }
}

fn answers(choice: &Choice, pick: &Pick) -> bool {
    let options: BTreeSet<_> = pick.options.iter().collect();
    let count = options.len() + usize::from(!pick.other.trim().is_empty());
    options.len() == pick.options.len()
        && (options.iter()).all(|option| usize::from(**option) < choice.options.len())
        && (count == 1 || (count > 1 && choice.several))
        && pick.other.len() <= MAX_PICK
        && pick.notes.len() <= MAX_PICK
}

impl Engine {
    /// Records a dialog of an agent here. Fails if the instance is not enabled,
    /// or the dialog is larger than `MAX_DIALOG` or not well formed.
    pub fn open_dialog(
        &mut self,
        claude_session: &str,
        ask: Ask,
        now: u64,
    ) -> Result<EntryId, EngineError> {
        let from = self.address(claude_session)?.agent;
        check(&ask)?;
        let own = self.id();
        let open = self.dialogs.open();
        let asked = open.filter(|(id, dialog, _)| id.author == own && dialog.from == from);
        if asked.count() >= MAX_OPEN {
            return Err(EngineError::TooManyQuestions);
        }
        self.record(Event::Dialog(Dialog { from, ask }), now)
    }

    /// Dialogs of this Human's agents that are open and have no valid answer,
    /// oldest first.
    pub fn dialogs(&self) -> Vec<Item> {
        let open = self.dialogs.open();
        let waiting = open.filter(|(id, _, answers)| {
            self.is_own_member(id.author) && self.first_valid(answers).is_none()
        });
        // One that cannot be read now is shown again later.
        self.items(waiting.map(|(id, ..)| id).collect())
            .unwrap_or_default()
    }

    /// The Human's answer, from any of their machines. Fails if the dialog is not
    /// open any more, or the answer does not fit: a pick for every question,
    /// known choices only, one of them unless several are allowed, and
    /// `DialogReply::Allow` for a permission.
    pub fn answer_dialog(
        &mut self,
        dialog: EntryId,
        reply: DialogReply,
        now: u64,
    ) -> Result<(), EngineError> {
        let open = self.dialogs.open_one(dialog);
        let open = open.filter(|(_, answers)| {
            self.members.contains(dialog.author) && self.first_valid(answers).is_none()
        });
        let (open, _) = open.ok_or(DialogError::Closed)?;
        if !fits(&open.dialog.ask, &reply) {
            return Err(DialogError::Invalid.into());
        }
        // Also if the clock of the machine that asks is far ahead.
        let asked = open.came.signed;
        self.record_over(Some(asked), Event::DialogAnswer { dialog, reply }, now)?;
        Ok(())
    }

    /// The first answer of a machine that is still one of this Human's. One that
    /// was removed has no say any more, whenever it answered.
    fn first_valid<'a>(&self, answers: &'a [Said]) -> Option<&'a Said> {
        let mut answers = answers.iter();
        answers.find(|said| self.is_own_member(said.id.author))
    }

    /// For a dialog of this machine: the first valid answer that arrived, and
    /// its entry, for `Closed::Murmur`. Once it is closed, the one that counted.
    pub fn dialog_reply(&self, dialog: EntryId) -> Option<(EntryId, DialogReply)> {
        if let Some((_, answers)) = self.dialogs.open_one(dialog) {
            let first = self.first_valid(answers);
            return first.map(|said| (said.id, said.reply.clone()));
        }
        let Some(Closed::Murmur(answer)) = self.dialog_end(dialog) else {
            return None;
        };
        match self.entry(answer).ok()??.event {
            Event::DialogAnswer { reply, .. } => Some((answer, reply)),
            _ => None,
        }
    }

    /// How a dialog ended, or `None` while it is open. One that is not known any
    /// more counts as cancelled.
    pub fn dialog_end(&self, dialog: EntryId) -> Option<Closed> {
        match self.dialogs.known.get(&dialog) {
            Some(known) if known.open.is_some() => None,
            Some(known) => known.end.or(Some(Closed::Cancelled)),
            None => Some(Closed::Cancelled),
        }
    }

    /// Ends a dialog of this machine. Doing it twice is safe. The first end
    /// counts, except that `Terminal` corrects `Murmur`.
    pub fn close_dialog(
        &mut self,
        dialog: EntryId,
        how: Closed,
        now: u64,
    ) -> Result<(), EngineError> {
        if dialog.author != self.id() {
            return Err(EngineError::Internal);
        }
        if may_follow(self.dialog_end(dialog), how) {
            self.record(Event::DialogClosed { dialog, how }, now)?;
        }
        Ok(())
    }

    /// Dialogs that this machine wrote and has not closed, with the name of the
    /// agent. After a start, the daemon closes those that nobody reclaims.
    pub fn own_dialogs(&self) -> Vec<(EntryId, Label)> {
        let own = self.id();
        let open = self.dialogs.open().filter(|(id, ..)| id.author == own);
        open.map(|(id, dialog, _)| (id, dialog.from.clone()))
            .collect()
    }
}
