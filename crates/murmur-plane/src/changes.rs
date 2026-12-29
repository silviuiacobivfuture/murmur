//! Finds out what changed in a project by asking again and again.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Comment, Id, InProject, Moment, PlaneError, WorkItem,
    v1::{
        comments, items, lists,
        marks::{self, Mark},
    },
};

/// A change becomes visible a little after the time it has. So whatever is this
/// much older than the newest is looked at again, in seconds.
const OVERLAP: i64 = 120;
/// More work items than this are told in several answers.
const ITEMS: usize = 500;
/// The comments of so many work items are read in one go.
const COMMENTS: usize = 20;
/// So many missing work items are asked for one by one.
const MISSING: usize = 20;
/// Up to so many changed work items are asked for one by one.
const SINGLE: usize = 3;

/// What was already seen of a project. It is small, about 70 bytes for each work
/// item, and can be stored with serde.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watch {
    /// Nothing older than this is told while everything is seen for the first time.
    since: Option<Moment>,
    /// Whether everything was seen once.
    is_complete: bool,
    /// All work items that were told, with the time of the change.
    known: BTreeMap<Id, Moment>,
    /// The comments that were told, for each work item whose comments were read.
    comments: BTreeMap<Id, BTreeMap<Id, Moment>>,
    /// Work items whose comments are still to be read.
    unread: BTreeSet<Id>,
}

impl Watch {
    /// The first answer tells everything that is there.
    pub fn new() -> Self {
        Self::default()
    }

    /// The first answer tells only what changed at this moment or later, by the
    /// clock of the server.
    pub fn since(moment: Moment) -> Self {
        Self {
            since: Some(moment),
            ..Self::default()
        }
    }

    /// What a list of all work items has that was not told yet.
    #[cfg(any(test, feature = "false-board"))]
    pub(crate) fn compare(&self, mut items: Vec<WorkItem>) -> Changes {
        let here: BTreeSet<_> = items.iter().map(|item| item.id).collect();
        items.retain(|item| self.known.get(&item.id) != Some(&item.updated));
        items.retain(|item| self.is_complete || !self.is_old(item.updated));
        items.sort_by_key(|item| (item.updated, item.number));
        let gone: Vec<_> = self.known.keys().copied().collect();
        let gone: Vec<_> = gone.into_iter().filter(|id| !here.contains(id)).collect();
        let mut watch = self.clone();
        watch.is_complete = true;
        watch.known.retain(|id, _| here.contains(id));
        watch
            .known
            .extend(items.iter().map(|item| (item.id, item.updated)));
        Changes {
            items,
            gone,
            comments: Vec::new(),
            has_more: false,
            watch,
        }
    }

    /// Whether a change is too old to be told at the beginning.
    fn is_old(&self, updated: Moment) -> bool {
        self.since.is_some_and(|since| updated < since)
    }
}

/// Something that happened to a comment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CommentChange {
    New(Comment),
    Edited(Comment),
    Deleted { item: Id, id: Id },
}

/// What changed since the last look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// New and changed work items as they are now, the oldest change first. Several
    /// changes to one are told once. One is also told if only a comment or relation
    /// was added, or if murmur itself changed it.
    pub items: Vec<WorkItem>,
    /// Work items that are no longer there. Plane does not say whether they were
    /// deleted or archived. One that is taken out of the archive is told as new.
    pub gone: Vec<Id>,
    pub comments: Vec<CommentChange>,
    /// Whether there is more to tell at once, without waiting.
    pub has_more: bool,
    /// For the next look.
    pub watch: Watch,
}

pub(crate) fn look(
    at: &InProject,
    watch: &Watch,
    wants_comments: impl Fn(&WorkItem) -> bool,
) -> Result<Changes, PlaneError> {
    let mut watch = watch.clone();
    let (mut fresh, gone) = compare(at, &watch)?;
    for id in &gone {
        watch.known.remove(id);
        watch.comments.remove(id);
        watch.unread.remove(id);
    }
    if !watch.is_complete {
        let old = fresh.extract_if(.., |mark| watch.is_old(mark.updated));
        let old: Vec<_> = old.collect();
        watch
            .known
            .extend(old.iter().map(|mark| (mark.id, mark.updated)));
    }
    // Those that changed last can be read together; the others follow.
    fresh.sort_by_key(|mark| std::cmp::Reverse((mark.updated, mark.id)));
    let has_more = fresh.len() > ITEMS;
    fresh.truncate(ITEMS);
    let mut items = read(at, &fresh)?;
    items.sort_by_key(|item| (item.updated, item.number));
    for item in &items {
        watch.known.insert(item.id, item.updated);
        if wants_comments(item) {
            watch.unread.insert(item.id);
        }
    }
    let comments = read_comments(at, &mut watch)?;
    watch.is_complete |= !has_more;
    Ok(Changes {
        items,
        gone,
        comments,
        has_more: has_more || !watch.unread.is_empty(),
        watch,
    })
}

/// Which work items are new or changed, and which are gone.
fn compare(at: &InProject, watch: &Watch) -> Result<(Vec<Mark>, Vec<Id>), PlaneError> {
    let newest = watch.known.values().max().copied();
    let from = newest.map(|newest| newest.before(OVERLAP));
    let recent = watch.known.values().filter(|at| Some(**at) >= from).count();
    let size = if newest.is_some() {
        (recent + 20).max(50)
    } else {
        usize::MAX
    };
    let head = marks::head(at, size)?;
    // Of a project that was archived Plane shows an empty list.
    if head.total == 0 && !watch.known.is_empty() && lists::project(at)?.is_archived {
        return Err(PlaneError::NotFound("this project, unless in its archive"));
    }
    let is_fresh = |id: &Id, updated: &Moment| watch.known.get(id) != Some(updated);
    let fresh: Vec<_> = head
        .marks
        .iter()
        .filter(|mark| is_fresh(&mark.id, &mark.updated))
        .copied()
        .collect();
    if head.is_all {
        let there: BTreeSet<_> = head.marks.iter().map(|mark| mark.id).collect();
        let gone = watch.known.keys().filter(|id| !there.contains(id));
        return Ok((fresh, gone.copied().collect()));
    }
    // What lies behind the end of the page is known if the page reaches back far
    // enough. And nothing is gone if the project has as many as it should have.
    let reaches_back = head.marks.last().map(|mark| mark.updated) < from;
    let new = fresh
        .iter()
        .filter(|mark| !watch.known.contains_key(&mark.id));
    if reaches_back && watch.known.len() + new.count() == head.total {
        return Ok((fresh, Vec::new()));
    }
    let (all, is_sure) = marks::all(at)?;
    let fresh = all
        .iter()
        .filter(|(id, updated)| is_fresh(id, updated))
        .map(|(id, updated)| Mark {
            id: *id,
            updated: *updated,
        })
        .collect();
    if !is_sure {
        // The next look finds what is gone, since the numbers still differ.
        return Ok((fresh, Vec::new()));
    }
    let mut gone = Vec::new();
    for id in watch
        .known
        .keys()
        .filter(|id| !all.contains_key(id))
        .take(MISSING)
    {
        // One could have been added while another was deleted.
        match items::get(at, *id) {
            Err(PlaneError::NotFound(_)) => gone.push(*id),
            other => drop(other?),
        }
    }
    Ok((fresh, gone))
}

/// The whole work items for these marks. One that disappeared meanwhile is left
/// out, and the next look tells that it is gone.
fn read(at: &InProject, fresh: &[Mark]) -> Result<Vec<WorkItem>, PlaneError> {
    let mut wanted: BTreeSet<_> = fresh.iter().map(|mark| mark.id).collect();
    let mut found = Vec::new();
    if let Some(oldest) = fresh.iter().map(|mark| mark.updated).min()
        && wanted.len() > SINGLE
    {
        let (mut skip, mut size) = (0, 100);
        while !wanted.is_empty() {
            let (page, has_next) = marks::whole(at, skip, &mut size)?;
            let is_past = page.last().is_none_or(|item| item.updated < oldest);
            found.extend(page.into_iter().filter(|item| wanted.remove(&item.id)));
            skip += size;
            if is_past || !has_next {
                break;
            }
        }
    }
    // Pages can miss one if several have the same time.
    for id in wanted {
        match items::get(at, id) {
            Ok(item) => found.push(item),
            Err(PlaneError::NotFound(_)) => {}
            Err(error) => return Err(error),
        }
    }
    Ok(found)
}

fn read_comments(at: &InProject, watch: &mut Watch) -> Result<Vec<CommentChange>, PlaneError> {
    let mut changes = Vec::new();
    let next: Vec<_> = watch.unread.iter().take(COMMENTS).copied().collect();
    for item in next {
        watch.unread.remove(&item);
        let now = match comments::all(at, item) {
            Ok(now) => now,
            Err(PlaneError::NotFound(_)) => continue,
            Err(error) => return Err(error),
        };
        let marks = now.iter().map(|one| (one.id, one.updated)).collect();
        let before = watch.comments.insert(item, marks);
        let is_first = before.is_none();
        let mut before = before.unwrap_or_default();
        for comment in now {
            match before.remove(&comment.id) {
                Some(updated) if updated == comment.updated => {}
                Some(_) => changes.push(CommentChange::Edited(comment)),
                None if is_first && watch.is_old(comment.updated) => {}
                None => changes.push(CommentChange::New(comment)),
            }
        }
        let deleted = before.into_keys();
        changes.extend(deleted.map(|id| CommentChange::Deleted { item, id }));
    }
    Ok(changes)
}
