//! The fields of a work item besides its text and state: priority, dates and size. Each
//! always means the same, see `murmur_proto::PlanePart`.

use murmur_plane::{Change, Date, EstimatePoint, Id, NewWorkItem, WorkItem, WorkItemChange};
use murmur_proto::{
    EntryId, Estimate, MAX_EXPECT_MILLIS, Priority, TaskAct, TaskEntry, TaskId, day_of,
};

use super::desk::Desk;
use crate::hub::now;

const MINUTE: u64 = 60_000;
const HOUR: u64 = 60 * MINUTE;

pub(super) fn priority(plane: murmur_plane::Priority) -> Priority {
    match plane {
        murmur_plane::Priority::Urgent => Priority::Urgent,
        murmur_plane::Priority::High => Priority::High,
        murmur_plane::Priority::Medium => Priority::Medium,
        murmur_plane::Priority::Low => Priority::Low,
        murmur_plane::Priority::None => Priority::None,
    }
}

fn in_plane(priority: Priority) -> murmur_plane::Priority {
    match priority {
        Priority::Urgent => murmur_plane::Priority::Urgent,
        Priority::High => murmur_plane::Priority::High,
        Priority::Medium => murmur_plane::Priority::Medium,
        Priority::Low => murmur_plane::Priority::Low,
        Priority::None => murmur_plane::Priority::None,
    }
}

/// The day of a moment. 0 stands for none.
fn day(millis: u64) -> Option<Date> {
    (millis > 0).then(|| day_of(millis).parse().ok()).flatten()
}

/// Such as 1.5, in hours. `None` if it is no number, or too large for a task.
fn hours(value: &str) -> Option<u64> {
    let value = value.trim();
    let (whole, part) = value.split_once(['.', ',']).unwrap_or((value, "0"));
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|one| one.is_ascii_digit());
    if !is_number(whole) || !is_number(part) {
        return None;
    }
    let tenth = part.chars().next()?.to_digit(10)?;
    let whole: u64 = whole.parse().ok()?;
    let minutes = whole.checked_mul(60)?.checked_add(u64::from(tenth) * 6)?;
    Some(minutes.checked_mul(MINUTE)?.min(MAX_EXPECT_MILLIS))
}

/// The time that each step of a scale stands for. Numbers are hours. Of words, such as S and
/// M, the smallest is up to an hour, and each next one is twice as long.
pub(super) fn sizes(points: &[EstimatePoint]) -> Vec<(Id, Estimate)> {
    let numbers: Option<Vec<_>> = points.iter().map(|one| hours(&one.value)).collect();
    let times = numbers.unwrap_or_else(|| {
        let double = |index| HOUR.saturating_mul(1 << u32::min(index, 20));
        let all = (0_u32..).take(points.len());
        all.map(|index| double(index).min(MAX_EXPECT_MILLIS))
            .collect()
    });
    let mut steps: Vec<_> = points.iter().zip(times).collect();
    steps.sort_by_key(|(_, time)| *time);
    // No work takes no time, so a 0 says nothing.
    steps.retain(|(_, time)| *time > 0);
    let count = steps.len();
    let over: Vec<_> = [0]
        .into_iter()
        .chain(steps.iter().map(|one| one.1))
        .collect();
    let steps = steps.into_iter().enumerate();
    let size = |(index, (point, time)): (usize, (&EstimatePoint, u64))| {
        let estimate = Estimate {
            word: point.value.clone(),
            over: over.get(index).copied().unwrap_or(0),
            most: (index + 1 < count).then_some(time),
            expect: time,
        };
        (point.id, estimate)
    };
    steps.map(size).collect()
}

fn size_for(points: &[EstimatePoint], expect: u64) -> Option<Id> {
    let all = sizes(points);
    let found = all.iter().find(|(_, size)| size.fits(expect));
    found.map(|(id, _)| *id)
}

fn to<T: PartialEq>(wanted: Option<T>, now: &Option<T>) -> Change<T> {
    match wanted {
        wanted if wanted == *now => Change::Keep,
        Some(wanted) => Change::To(wanted),
        None => Change::Clear,
    }
}

/// What an act changes of these fields. Plane refuses a start after the due date.
pub(super) fn set(
    change: &mut WorkItemChange,
    item: &WorkItem,
    act: &TaskAct,
    points: &[EstimatePoint],
) {
    match act {
        TaskAct::Priority { priority, .. } => {
            change.priority = Some(in_plane(*priority)).filter(|one| *one != item.priority);
        }
        TaskAct::Time { due, expect, .. } => {
            if let Some(due) = due {
                let due = day(*due);
                change.target = to(due, &item.target);
                if let Some(due) = due.filter(|due| item.start.is_some_and(|start| start > *due)) {
                    change.start = Change::To(due);
                }
            }
            if let Some(expect) = expect.filter(|_| !points.is_empty()) {
                change.estimate = to(size_for(points, expect), &item.estimate);
            }
        }
        TaskAct::Begin { .. } => {
            let today = day(now());
            let is_later = item.start.is_none_or(|start| Some(start) > today);
            let is_late = item.target.is_some_and(|target| Some(target) < today);
            if let Some(today) = today.filter(|_| is_later && !is_late) {
                change.start = Change::To(today);
            }
        }
        _ => {}
    }
}

impl Desk {
    /// What is said about a new task in the same breath, so that one request is enough.
    /// Each act finds then that it is done already.
    pub(super) fn said_with(
        &self,
        project: Id,
        made: EntryId,
        later: &[&(EntryId, TaskEntry)],
    ) -> NewWorkItem {
        let task = TaskId::New(made);
        let shelf = self.shelves.get(&project);
        let lists = shelf.and_then(|shelf| shelf.lists.as_ref());
        let points = lists.map_or(&[][..], |lists| &lists.points);
        let mut new = NewWorkItem::default();
        let mut about = later.iter().skip(1);
        let is_same = |one: &&&(EntryId, TaskEntry)| one.1.act.task() == Some(&task);
        while let Some((id, entry)) = about.find(is_same) {
            match &entry.act {
                // Another machine could still be told that it may not.
                _ if id.author != made.author => break,
                TaskAct::Priority { priority, .. } => new.priority = in_plane(*priority),
                TaskAct::Time { due, expect, .. } => {
                    new.target = due.map_or(new.target, day);
                    new.estimate = expect.map_or(new.estimate, |one| size_for(points, one));
                }
                TaskAct::Plan { part_of, .. } => {
                    let goal = part_of.as_ref().and_then(|goal| self.item_of(goal));
                    new.parent = goal.or(new.parent);
                }
                TaskAct::Risk { .. } | TaskAct::Gate { .. } => {}
                _ => break,
            }
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plane::tests::server::id;

    fn scale(values: &[&str]) -> Vec<EstimatePoint> {
        let point = |(number, value): (u32, &&str)| EstimatePoint {
            id: id(number),
            order: i64::from(number),
            value: (*value).into(),
        };
        (1..).zip(values).map(point).collect()
    }

    #[test]
    fn numbers_are_hours_and_words_double() {
        let word = |values: &[&str], expect: u64| {
            let points = scale(values);
            let found = size_for(&points, expect).unwrap();
            let found = points.into_iter().find(|one| one.id == found);
            found.unwrap().value
        };
        let numbers = ["0", "1", "2", "3", "5", "8"];
        assert_eq!(word(&numbers, 30 * MINUTE), "1");
        assert_eq!(word(&numbers, HOUR), "1");
        assert_eq!(word(&numbers, 4 * HOUR), "5");
        assert_eq!(word(&numbers, 50 * HOUR), "8");
        assert_eq!(word(&["0,5", "1.5"], HOUR), "1.5");
        let words = ["XS", "S", "M", "L"];
        assert_eq!(word(&words, HOUR), "XS");
        assert_eq!(word(&words, 3 * HOUR), "M");
        assert_eq!(word(&words, 90 * HOUR), "L");
        assert_eq!(size_for(&[], HOUR), None);
        assert_eq!(size_for(&scale(&numbers), 0), None, "0 takes it away");
    }

    #[test]
    fn a_scale_of_any_length_has_a_time_for_each_step() {
        let many: Vec<_> = (0..100).map(|number| format!("step {number}")).collect();
        let many: Vec<_> = many.iter().map(String::as_str).collect();
        let sizes = sizes(&scale(&many));
        assert_eq!(sizes.len(), 100);
        assert!(
            sizes
                .iter()
                .all(|(_, size)| (1..=MAX_EXPECT_MILLIS).contains(&size.expect))
        );
        assert_eq!(hours("99999999999999999999"), None);
        assert_eq!(hours("-3"), None);
    }
}
