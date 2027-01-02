use serde_json::{Map, Value, json};

use super::{
    deleted, settle,
    wire::{ITEM, WireItem},
    written,
};
use crate::{
    Change, Created, External, Id, InProject, InWorkspace, NewWorkItem, PlaneError, WorkItem,
    WorkItemChange, Written,
    http::Write,
    text::encode,
    write::{check_dates, check_external, check_html, check_name},
};

const MISSING: &str = "this work item";

pub(crate) fn by_name(at: &InWorkspace, name: &str) -> Result<WorkItem, PlaneError> {
    let parts = name.trim().rsplit_once('-').filter(|(key, number)| {
        !key.is_empty()
            && key.chars().all(char::is_alphanumeric)
            && !number.is_empty()
            && number.len() < 10
            && number.bytes().all(|byte| byte.is_ascii_digit())
    });
    let (key, number) = parts.ok_or(PlaneError::Input("a work item is named like WEB-12"))?;
    let key = encode(&key.to_uppercase());
    let path = at.v1(&format!("work-items/{key}-{number}/?fields={ITEM}"));
    at.http.get_json::<WireItem>(&path, MISSING).map(Into::into)
}

pub(crate) fn get(at: &InProject, id: Id) -> Result<WorkItem, PlaneError> {
    let path = at.v1_item(id, &format!("?fields={ITEM}"));
    at.http.get_json::<WireItem>(&path, MISSING).map(Into::into)
}

pub(crate) fn by_external(
    at: &InProject,
    external: &External,
) -> Result<Option<WorkItem>, PlaneError> {
    check_external(Some(external))?;
    let path = at.v1(&format!(
        "work-items/?external_id={}&external_source={}&fields={ITEM}",
        encode(&external.id),
        encode(&external.source)
    ));
    match at.http.get_json::<WireItem>(&path, MISSING) {
        Ok(item) => Ok(Some(item.into())),
        Err(PlaneError::NotFound(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Plane refuses a description that is empty altogether.
fn filled(html: &str) -> &str {
    if html.trim().is_empty() {
        "<p></p>"
    } else {
        html
    }
}

/// Plane leaves out whom it cannot assign, and foreign labels, without an error.
fn outcome(item: WorkItem, assignees: &[Id], labels: &[Id]) -> Written {
    let missing = |wanted: &[Id], got: &[Id]| {
        let missing = wanted.iter().filter(|id| !got.contains(id));
        missing.copied().collect()
    };
    Written {
        not_assigned: missing(assignees, &item.assignees),
        not_labelled: missing(labels, &item.labels),
        item,
    }
}

pub(crate) fn create(at: &InProject, new: &NewWorkItem) -> Result<Created<Written>, PlaneError> {
    check_name(&new.title)?;
    check_html(new.description.as_deref().unwrap_or_default())?;
    check_dates(new.start, new.target)?;
    check_external(new.external.as_ref())?;
    let mut body = Map::new();
    let mut set = |name: &str, value: Value| {
        if !value.is_null() {
            body.insert(name.into(), value);
        }
    };
    set("name", json!(new.title.trim()));
    set(
        "description_html",
        json!(new.description.as_deref().map(filled)),
    );
    set("state", json!(new.state));
    set("priority", json!(new.priority));
    set("assignees", json!(new.assignees));
    set("labels", json!(new.labels));
    set("parent", json!(new.parent));
    set("start_date", json!(new.start));
    set("target_date", json!(new.target));
    set("estimate_point", json!(new.estimate));
    if let Some(external) = &new.external {
        set("external_source", json!(external.source));
        set("external_id", json!(external.id));
    }
    let what = "created the work item";
    let write = Write {
        method: "POST",
        path: at.v1("work-items/"),
        body: Some(&body.into()),
        what,
    };
    let done = |item, is_new| Created {
        value: outcome(item, &new.assignees, &new.labels),
        is_new,
    };
    let exists = PlaneError::Conflict("a work item with this external ID exists, but is not found");
    let made = at.http.write(&write).and_then(|answer| {
        if let (409, Some(external)) = (answer.status, &new.external) {
            let item = by_external(at, external)?.ok_or(exists)?;
            return Ok(done(item, false));
        }
        let answer = at.http.good(answer, "this project")?;
        let item = at.http.json::<WireItem>(&answer);
        let item = item.map_err(|_| PlaneError::Unsure(what))?;
        Ok(done(item.into(), true))
    });
    match (made, &new.external) {
        (Err(PlaneError::Unsure(_)), Some(external)) => {
            settle(&at.http, what, || by_external(at, external)).map(|item| done(item, false))
        }
        (other, _) => other,
    }
}

fn changed<T: serde::Serialize>(change: &Change<T>) -> Option<Value> {
    match change {
        Change::Keep => None,
        Change::Clear => Some(Value::Null),
        Change::To(value) => Some(json!(value)),
    }
}

/// Whether the work item is already as it should be. What Plane may have altered
/// cannot be compared, and then it is not known.
fn is_done(item: &WorkItem, change: &WorkItemChange) -> bool {
    fn same<T: PartialEq>(change: &Change<T>, now: &Option<T>) -> bool {
        match change {
            Change::Keep => true,
            Change::Clear => now.is_none(),
            Change::To(value) => now.as_ref() == Some(value),
        }
    }
    let same_ids = |wanted: &Option<Vec<Id>>, now: &[Id]| {
        wanted.as_ref().is_none_or(|wanted| {
            wanted.iter().all(|id| now.contains(id)) && now.iter().all(|id| wanted.contains(id))
        })
    };
    change.description.is_none()
        && change
            .title
            .as_ref()
            .is_none_or(|title| title.trim() == item.title)
        && change.state.is_none_or(|state| Some(state) == item.state)
        && change
            .priority
            .is_none_or(|priority| priority == item.priority)
        && same_ids(&change.assignees, &item.assignees)
        && same_ids(&change.labels, &item.labels)
        && same(&change.parent, &item.parent)
        && same(&change.start, &item.start)
        && same(&change.target, &item.target)
        && same(&change.estimate, &item.estimate)
}

pub(crate) fn change(
    at: &InProject,
    id: Id,
    change: &WorkItemChange,
) -> Result<Written, PlaneError> {
    if let Some(title) = &change.title {
        check_name(title)?;
    }
    check_html(change.description.as_deref().unwrap_or_default())?;
    if let (Change::To(start), Change::To(target)) = (change.start, change.target) {
        check_dates(Some(start), Some(target))?;
    }
    let properties = [
        (
            "name",
            change.title.as_ref().map(|title| json!(title.trim())),
        ),
        (
            "description_html",
            change.description.as_ref().map(|html| json!(filled(html))),
        ),
        ("state", change.state.map(|state| json!(state))),
        ("priority", change.priority.map(|priority| json!(priority))),
        ("assignees", change.assignees.as_ref().map(|ids| json!(ids))),
        ("labels", change.labels.as_ref().map(|ids| json!(ids))),
        ("parent", changed(&change.parent)),
        ("start_date", changed(&change.start)),
        ("target_date", changed(&change.target)),
        ("estimate_point", changed(&change.estimate)),
    ];
    let body: Map<_, _> = properties
        .into_iter()
        .filter_map(|(name, value)| Some((name.to_owned(), value?)))
        .collect();
    if body.is_empty() {
        return get(at, id).map(|item| outcome(item, &[], &[]));
    }
    let what = "changed the work item";
    let write = Write {
        method: "PATCH",
        path: at.v1_item(id, ""),
        body: Some(&body.into()),
        what,
    };
    let item = match written::<WireItem>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            get(at, id).map(|item| Some(item).filter(|item| is_done(item, change)))
        })?,
        other => other?.into(),
    };
    let ids = |wanted: &Option<Vec<Id>>| wanted.clone().unwrap_or_default();
    Ok(outcome(item, &ids(&change.assignees), &ids(&change.labels)))
}

pub(crate) fn delete(at: &InProject, id: Id) -> Result<(), PlaneError> {
    deleted(&at.http, at.v1_item(id, ""), MISSING, || {
        Ok(matches!(get(at, id), Err(PlaneError::NotFound(_))))
    })
}
