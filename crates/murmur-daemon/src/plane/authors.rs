//! Who wrote the text of a task in Plane, when murmur works with the Human's own account.
//!
//! With an account of its own, Plane names murmur for what murmur does. With one account
//! for both, "last changed by" is the Human also after murmur set a label. If somebody
//! else wrote the text just before that, it must not pass for the Human's. So the history
//! of the task has to show that they wrote this text. If it does not, they are asked
//! again. Nothing is guessed here.

use std::{thread, time::Duration};

use murmur_engine::text_mark;
use murmur_plane::{Activity, Board, History, Id, Moment, PlaneError, WorkItem, html_to_text};
use murmur_proto::{PlaneKey, TaskId};

use super::{change::softly, desk::Desk, orders::Orders, shelf::task_id};

/// Plane writes the history a moment after the change.
const AGAIN: Duration = Duration::from_secs(1);
const LOOKS: usize = 3;
/// In one look. Nobody writes more by hand, and each takes a request.
const MOST: usize = 10;

/// A text that the Human allowed, as the room had it last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Before {
    pub(super) title: String,
    /// The text, as `text_mark` tells it.
    pub(super) seen: String,
    /// When the task was changed last, in milliseconds.
    pub(super) since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Proof {
    /// They wrote exactly this.
    Yes,
    /// The last change was theirs. Of several in a row Plane keeps only the first text.
    Perhaps,
    /// The history does not explain the text, or not yet.
    Missing,
    /// Somebody else wrote at it.
    No,
}

/// Whether murmur works with the Human's own account. Names can differ, as people change
/// theirs.
pub(super) fn is_one(key: &PlaneKey) -> bool {
    let id = |person: &Option<murmur_proto::PlanePerson>| person.as_ref().map(|one| one.id.clone());
    key.you.is_some() && id(&key.you) == id(&key.account)
}

/// Whether `you` wrote the text that a task has now.
fn proof(before: &Before, item: &WorkItem, history: &History, you: Id) -> Proof {
    let start = i64::try_from(before.since).unwrap_or(i64::MAX / 1_000) * 1_000;
    let start = Moment::from_micros(start);
    let is_covered = history.is_whole || history.acts.iter().any(|act| act.at < start);
    let plain = |html: &str| html_to_text(html);
    // The step of somebody else that made the text of before can be told a moment after
    // it. The Human allowed that one.
    let is_old = |act: &Activity| match act.field.as_str() {
        _ if act.by == Some(you) => false,
        Activity::TITLE => act.value == before.title,
        _ => text_mark(&before.title, &plain(&act.value)) == before.seen,
    };
    let acts = history.acts.iter().filter(|act| act.at >= start);
    let acts: Vec<_> = acts.filter(|act| act.is_text() && !is_old(act)).collect();
    if !is_covered || acts.iter().any(|act| act.by != Some(you)) {
        return Proof::No;
    }
    let last = |field| acts.iter().find(|act| act.field == field);
    let text = &item.description.text;
    if item.title != before.title && last(Activity::TITLE).is_none_or(|act| act.value != item.title)
    {
        return Proof::Missing;
    }
    if text_mark(&before.title, text) == before.seen {
        return Proof::Yes;
    }
    match last(Activity::TEXT) {
        Some(act) if plain(&act.value) == *text => Proof::Yes,
        // Nothing may have come after it, or that could be what is missing here.
        Some(_)
            if history
                .acts
                .first()
                .is_some_and(|act| act.at >= item.updated) =>
        {
            Proof::Perhaps
        }
        _ => Proof::Missing,
    }
}

impl Desk {
    /// Finds out for each text that is new whether the Human wrote it. Only for texts that
    /// they had allowed: nothing else depends on it. Does nothing if murmur has an account
    /// of its own.
    pub(super) fn find_authors(&mut self, orders: &Orders) -> Result<(), PlaneError> {
        let Some(you) = self.known.you.filter(|_| self.known.is_one()) else {
            return Ok(());
        };
        let mut new = Vec::new();
        for (project, shelf) in &self.shelves {
            for item in shelf.items.values() {
                let Some(before) = orders.before.get(&task_id(*project, item.id)) else {
                    continue;
                };
                let text = text_mark(&item.title, &item.description.text);
                let is_judged = self.judged.get(&item.id).is_some_and(|(of, _)| *of == text);
                if text != before.seen && !is_judged {
                    new.push((*project, item.clone(), text, before));
                }
            }
        }
        for (project, item, text, before) in new.into_iter().take(MOST) {
            // murmur wrote it, perhaps for an agent in another room.
            let is_murmurs = item
                .external
                .as_ref()
                .is_some_and(|of| of.source == "murmur");
            let is_theirs = item.updated_by == Some(you)
                && !is_murmurs
                && self.is_by_you(project, &item, before, you)?;
            self.judged.insert(item.id, (text, is_theirs));
        }
        Ok(())
    }

    fn is_by_you(
        &self,
        project: Id,
        item: &WorkItem,
        before: &Before,
        you: Id,
    ) -> Result<bool, PlaneError> {
        let mut was_likely = false;
        for look in 0..LOOKS {
            if look > 0 {
                thread::sleep(AGAIN);
            }
            let history = softly(self.board.history(project, item.id))?;
            let found = history.map(|history| proof(before, item, &history, you));
            match found.unwrap_or(Proof::No) {
                Proof::Yes => return Ok(true),
                Proof::No => return Ok(false),
                // Time enough for the step of somebody else that Plane had not written.
                Proof::Perhaps if was_likely => return Ok(true),
                other => was_likely = other == Proof::Perhaps,
            }
        }
        Ok(false)
    }

    /// Tasks whose text the Human wrote, each with that text. With an account of its own
    /// for murmur, Plane says who changed a task last, and not what they changed. So if
    /// somebody else wrote the text just before that, between two looks, it passes for
    /// the Human's.
    pub(super) fn by_human(&self) -> Vec<(TaskId, String)> {
        let Some(you) = self.known.you else {
            return Vec::new();
        };
        let shelves = self.shelves.iter();
        let items = shelves.flat_map(|(project, shelf)| {
            let items = shelf.items.values().map(|item| (*project, item));
            items.filter(|(_, item)| item.updated_by == Some(you))
        });
        let texts = items.filter_map(|(project, item)| {
            let text = text_mark(&item.title, &item.description.text);
            let is_proven = || self.judged.get(&item.id) == Some(&(text.clone(), true));
            let is_theirs = !self.known.is_one() || is_proven();
            is_theirs.then(|| (task_id(project, item.id), text))
        });
        texts.collect()
    }
}
