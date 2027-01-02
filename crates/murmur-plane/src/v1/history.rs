//! What was done to a work item, by whom.

use serde::Deserialize;

use super::page;
use crate::{Activity, History, Id, InProject, Moment, PlaneError};

/// The newest are enough: whoever asks wants to know about a change of just now.
const NEWEST: usize = 100;
const FIELDS: &str = "created_at,field,new_value,actor";

#[derive(Deserialize)]
struct WireActivity {
    created_at: Moment,
    field: Option<String>,
    new_value: Option<String>,
    actor: Option<Id>,
}

pub(crate) fn newest(at: &InProject, item: Id) -> Result<History, PlaneError> {
    let path = at.v1_item(item, "activities/");
    let query = format!("&order_by=-created_at&fields={FIELDS}");
    let page = page::<WireActivity>(&at.http, &path, &query, NEWEST, 0, "this work item")?;
    let acts = page.results.into_iter().map(|one| Activity {
        at: one.created_at,
        field: one.field.unwrap_or_default(),
        value: one.new_value.unwrap_or_default(),
        by: one.actor,
    });
    let mut acts: Vec<_> = acts.collect();
    // A server that does not know the order gives the oldest first.
    acts.sort_by_key(|one| std::cmp::Reverse(one.at));
    Ok(History {
        acts,
        is_whole: !page.next_page_results,
    })
}
