//! What can be written to Plane.

use crate::{Date, External, Id, PlaneError, Priority};

/// The longest name or title, in characters.
const NAME: usize = 255;
/// Plane refuses a request of more than 5 MiB. JSON can make a text longer.
const HTML: usize = 1024 * 1024;

/// A work item to create. Only the title is needed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewWorkItem {
    pub title: String,
    /// HTML; see [`text_to_html`](crate::text_to_html). Plane removes what it
    /// does not allow.
    pub description: Option<String>,
    /// The default state of the project if it is left out.
    pub state: Option<Id>,
    pub priority: Priority,
    pub assignees: Vec<Id>,
    pub labels: Vec<Id>,
    /// Has to be in the same project.
    pub parent: Option<Id>,
    pub start: Option<Date>,
    pub target: Option<Date>,
    pub estimate: Option<Id>,
    /// Without it a repeated attempt can make a second work item.
    pub external: Option<External>,
}

/// What happens to one property of a work item.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Change<T> {
    #[default]
    Keep,
    Clear,
    To(T),
}

/// Changes to a work item. What is `None` or `Keep` stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WorkItemChange {
    pub title: Option<String>,
    /// HTML that replaces the whole description.
    pub description: Option<String>,
    pub state: Option<Id>,
    pub priority: Option<Priority>,
    /// Replaces all of them, also those that somebody else just added.
    pub assignees: Option<Vec<Id>>,
    /// Replaces all of them, also those that somebody else just added.
    pub labels: Option<Vec<Id>>,
    pub parent: Change<Id>,
    pub start: Change<Date>,
    pub target: Change<Date>,
    pub estimate: Change<Id>,
}

/// A module to create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewModule {
    pub name: String,
    /// Such as [`Module::PLANNED`](crate::Module::PLANNED).
    pub status: &'static str,
    pub target: Option<Date>,
    pub external: External,
}

/// What came of creating something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created<T> {
    pub value: T,
    /// `false` if it was there already, which is what a repeated attempt finds, or
    /// if the answer was lost and it was then found in Plane. It is returned as it
    /// is, not changed to what was asked for.
    pub is_new: bool,
}

/// A work item after it was written, with what Plane left out without an error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Written {
    pub item: crate::WorkItem,
    /// Those that did not get it, because they are not members of the project or
    /// only guests. If none is left, Plane gives a new item to the default
    /// assignee of the project.
    pub not_assigned: Vec<Id>,
    /// Labels that are not of this project.
    pub not_labelled: Vec<Id>,
}

pub(crate) fn check_name(name: &str) -> Result<(), PlaneError> {
    if name.trim().is_empty() || name.chars().count() > NAME || name.contains(char::is_control) {
        return Err(PlaneError::Input(
            "a title or name is one line of 1 to 255 characters",
        ));
    }
    Ok(())
}

pub(crate) fn check_html(html: &str) -> Result<(), PlaneError> {
    if html.len() > HTML {
        return Err(PlaneError::Input("a text can have at most 1 MiB"));
    }
    Ok(())
}

pub(crate) fn check_dates(start: Option<Date>, target: Option<Date>) -> Result<(), PlaneError> {
    if start
        .zip(target)
        .is_some_and(|(start, target)| start > target)
    {
        return Err(PlaneError::Input("the start is after the target date"));
    }
    Ok(())
}

pub(crate) fn check_external(external: Option<&External>) -> Result<(), PlaneError> {
    let fits = |text: &str| {
        let length = text.chars().count();
        (1..=NAME).contains(&length) && text.trim() == text && !text.contains(char::is_control)
    };
    if external.is_some_and(|external| !fits(&external.source) || !fits(&external.id)) {
        return Err(PlaneError::Input(
            "an external ID and its source have 1 to 255 characters",
        ));
    }
    Ok(())
}
