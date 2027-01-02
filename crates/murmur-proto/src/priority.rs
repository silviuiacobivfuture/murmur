//! How important a task is, how large it is, and which one comes first.

use std::cmp::Reverse;

use serde::{Deserialize, Serialize};

use crate::TaskInfo;

/// As Plane has them. More important is greater.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum Priority {
    /// Nobody said so.
    #[default]
    None,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    /// The most important first, as people choose them.
    pub const ALL: [Self; 5] = [
        Self::Urgent,
        Self::High,
        Self::Medium,
        Self::Low,
        Self::None,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Self::None => "No priority",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Urgent => "Urgent",
        }
    }

    pub fn is_none(&self) -> bool {
        *self == Self::None
    }
}

/// How large somebody says in Plane that a task is, as the scale of its project has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Estimate {
    /// Such as 5 or XL.
    pub word: String,
    /// The time that it stands for, in milliseconds: more than `over`, and at most `most`.
    pub over: u64,
    /// `None` for the largest one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<u64>,
    /// What a task of this size is expected to take.
    pub expect: u64,
}

impl Estimate {
    /// Whether a task that should take so long has this size.
    pub fn fits(&self, expect: u64) -> bool {
        expect > self.over && self.most.is_none_or(|most| expect <= most)
    }
}

impl TaskInfo {
    /// What comes first among tasks that wait: the more important one, and then the one
    /// that is due earlier. The smallest is the first.
    pub fn turn(&self) -> (Reverse<Priority>, u64) {
        let due = self.place.time.due.unwrap_or(u64::MAX);
        (Reverse(self.place.priority), due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TaskPlace, TaskState, TaskTime};

    fn task(priority: Priority, due: Option<u64>) -> TaskInfo {
        TaskInfo {
            key: "SHOP-1".into(),
            title: "One can log in".into(),
            project: "SHOP".into(),
            state: TaskState::ToDo,
            marks: Vec::new(),
            worker: None,
            reviewer: None,
            since: 0,
            sent: true,
            seen: String::new(),
            place: TaskPlace {
                priority,
                time: TaskTime {
                    due,
                    ..TaskTime::default()
                },
                ..TaskPlace::default()
            },
        }
    }

    #[test]
    fn urgent_goes_before_high_and_a_near_day_before_a_far_one() {
        let order = [
            task(Priority::Urgent, None),
            task(Priority::High, Some(10)),
            task(Priority::High, Some(20)),
            task(Priority::High, None),
            task(Priority::Low, Some(1)),
            task(Priority::None, Some(1)),
            task(Priority::None, None),
        ];
        assert!(order.is_sorted_by(|a, b| a.turn() < b.turn()));
    }

    #[test]
    fn a_size_stands_for_a_range_of_time() {
        let size = Estimate {
            word: "M".into(),
            over: 10,
            most: Some(20),
            expect: 20,
        };
        assert!(!size.fits(10) && size.fits(11) && size.fits(20) && !size.fits(21));
        let largest = Estimate { most: None, ..size };
        assert!(largest.fits(1_000));
    }
}
