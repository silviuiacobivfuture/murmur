//! The lists behind looking for changes. Version 1 cannot leave out what is older
//! than a moment, but it can sort by the last change and tell only chosen fields.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::{
    PAGE, PAGES, page,
    wire::{ITEM, WireItem},
};
use crate::{Id, InProject, Moment, PlaneError, WorkItem};

const MISSING: &str = "this project";

/// A work item with nothing but the time of its last change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(crate) struct Mark {
    pub id: Id,
    #[serde(rename = "updated_at")]
    pub updated: Moment,
}

/// The work items that changed last.
pub(crate) struct Head {
    /// The newest first.
    pub marks: Vec<Mark>,
    /// Whether these are all.
    pub is_all: bool,
    /// How many the project has.
    pub total: usize,
}

pub(crate) fn head(at: &InProject, size: usize) -> Result<Head, PlaneError> {
    let query = "&order_by=-updated_at&fields=id,updated_at";
    let page = page::<Mark>(
        &at.http,
        &at.v1("work-items/"),
        query,
        size.min(PAGE),
        0,
        MISSING,
    )?;
    Ok(Head {
        is_all: !page.next_page_results,
        total: page.total_count,
        marks: page.results,
    })
}

/// All work items, sorted by their number: that is unique, while pages of a list
/// sorted by time can lose something if several have the same time.
///
/// The second value tells whether the list is surely complete. Something that is
/// deleted between two pages moves the rest up, and then one is missed.
pub(crate) fn all(at: &InProject) -> Result<(BTreeMap<Id, Moment>, bool), PlaneError> {
    let query = "&order_by=sequence_id&fields=id,updated_at";
    let path = at.v1("work-items/");
    let mut found = BTreeMap::new();
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(at.http.limits.pause);
        }
        found.clear();
        let mut totals = Vec::new();
        for number in 0..PAGES {
            let page = page::<Mark>(&at.http, &path, query, PAGE, number, MISSING)?;
            totals.push(page.total_count);
            let is_last = !page.next_page_results || page.results.is_empty();
            found.extend(page.results.iter().map(|mark| (mark.id, mark.updated)));
            if is_last {
                break;
            }
        }
        if totals.iter().all(|total| *total == found.len()) {
            return Ok((found, true));
        }
    }
    Ok((found, false))
}

/// Whole work items, sorted by their last change, from the `skip`-th on. If they are
/// too large together, fewer are asked for: `size` is made smaller.
pub(crate) fn whole(
    at: &InProject,
    skip: usize,
    size: &mut usize,
) -> Result<(Vec<WorkItem>, bool), PlaneError> {
    let query = format!("&order_by=-updated_at&fields={ITEM}");
    let path = at.v1("work-items/");
    loop {
        match page::<WireItem>(&at.http, &path, &query, *size, skip / *size, MISSING) {
            // `skip` stays a multiple, because each size divides the one before.
            Err(PlaneError::TooLarge { .. }) if *size > 1 => {
                *size = match *size {
                    100 => 20,
                    20 => 5,
                    _ => 1,
                };
            }
            other => {
                let page = other?;
                let items = page.results.into_iter().map(Into::into).collect();
                return Ok((items, page.next_page_results));
            }
        }
    }
}
