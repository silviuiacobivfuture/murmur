//! What the board in memory holds.

use std::collections::{BTreeMap, VecDeque};

use crate::{
    BoardError, Change, Comment, Id, Lists, Moment, PlaneError, RichText, WorkItem, WorkItemChange,
};

#[derive(Default)]
pub(super) struct World {
    pub(super) lists: BTreeMap<Id, Lists>,
    pub(super) items: BTreeMap<Id, WorkItem>,
    pub(super) comments: Vec<(Id, Comment)>,
    pub(super) modules: Vec<(Id, Id)>,
    /// Each comes after the second one.
    pub(super) after: Vec<(Id, Id)>,
    pub(super) next: u64,
    pub(super) faults: VecDeque<PlaneError>,
    pub(super) writes: usize,
}

impl World {
    pub(super) fn tick(&mut self) -> Moment {
        self.next += 1;
        let seconds = i64::try_from(self.next).unwrap_or(i64::MAX / 2_000_000);
        Moment::from_micros((1_800_000_000 + seconds) * 1_000_000)
    }

    pub(super) fn id(&mut self) -> Result<Id, BoardError> {
        self.next += 1;
        Ok(format!("00000000-0000-4000-9000-{:012}", self.next).parse()?)
    }

    pub(super) fn found(&self, project: Id, item: Id) -> Result<WorkItem, BoardError> {
        let found = self.items.get(&item).filter(|one| one.project == project);
        Ok(found
            .cloned()
            .ok_or(PlaneError::NotFound("this work item"))?)
    }

    pub(super) fn change(&mut self, item: &mut WorkItem, new: &WorkItemChange) {
        fn set<T: Clone>(old: &mut T, new: Option<&T>) {
            if let Some(new) = new {
                old.clone_from(new);
            }
        }
        fn turn<T: Copy>(old: &mut Option<T>, new: Change<T>) {
            match new {
                Change::Keep => {}
                Change::Clear => *old = None,
                Change::To(new) => *old = Some(new),
            }
        }
        set(&mut item.title, new.title.as_ref());
        let text = new.description.clone().map(RichText::new);
        set(&mut item.description, text.as_ref());
        if new.state.is_some() {
            item.state = new.state;
        }
        set(&mut item.priority, new.priority.as_ref());
        set(&mut item.assignees, new.assignees.as_ref());
        set(&mut item.labels, new.labels.as_ref());
        turn(&mut item.parent, new.parent);
        turn(&mut item.start, new.start);
        turn(&mut item.target, new.target);
        turn(&mut item.estimate, new.estimate);
        item.updated = self.tick();
        self.items.insert(item.id, item.clone());
    }
}
