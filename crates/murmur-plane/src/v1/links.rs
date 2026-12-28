//! What connects work items: relations, modules and cycles.

use serde::Deserialize;
use serde_json::json;

use super::{all, deleted, settle, wire::WireRelations, written};
use crate::{Id, InProject, PlaneError, Relation, RelationKind, http::Write};

const MISSING: &str = "this work item, module or cycle";

#[derive(Deserialize)]
struct Only {
    id: Id,
}

/// The work items of a module or cycle, whose folder is `modules` or `cycles`.
pub(crate) fn items(at: &InProject, folder: &str, id: Id) -> Result<Vec<Id>, PlaneError> {
    let list = if folder == "cycles" {
        "cycle-issues"
    } else {
        "module-issues"
    };
    let path = at.v1(&format!("{folder}/{id}/{list}/"));
    let found = all::<Only>(&at.http, &path, "&order_by=sequence_id&fields=id", MISSING)?;
    Ok(found.into_iter().map(|one| one.id).collect())
}

pub(crate) fn relations(at: &InProject, item: Id) -> Result<Vec<Relation>, PlaneError> {
    let path = at.v1_item(item, "relations/");
    at.http
        .get_json::<WireRelations>(&path, MISSING)
        .map(Into::into)
}

fn check_ids(items: &[Id]) -> Result<(), PlaneError> {
    if (1..=100).contains(&items.len()) {
        Ok(())
    } else {
        Err(PlaneError::Input("1 to 100 work items at once"))
    }
}

pub(crate) fn relate(
    at: &InProject,
    item: Id,
    kind: RelationKind,
    others: &[Id],
) -> Result<(), PlaneError> {
    check_ids(others)?;
    if others.contains(&item) {
        return Err(PlaneError::Input("a work item cannot be related to itself"));
    }
    let body = json!({"relation_type": kind, "issues": others});
    let what = "related the work items";
    let write = Write {
        method: "POST",
        path: at.v1_item(item, "relations/"),
        body: Some(&body),
        what,
    };
    let is_done = |related: &[Id]| others.iter().all(|other| related.contains(other));
    match written::<Vec<Only>>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            let all = relations(at, item)?;
            let related = all.iter().filter(|one| one.kind == kind);
            let related: Vec<_> = related.map(|one| one.item).collect();
            Ok(is_done(&related).then_some(()))
        }),
        // Plane keeps the relation that is there and says nothing.
        Ok(made) if !is_done(&made.iter().map(|one| one.id).collect::<Vec<_>>()) => Err(
            PlaneError::Conflict("some of them have another relation already, or do not exist"),
        ),
        other => other.map(|_| ()),
    }
}

pub(crate) fn add_to_module(at: &InProject, module: Id, new: &[Id]) -> Result<(), PlaneError> {
    #[derive(Deserialize)]
    struct Entry {
        issue: Id,
    }
    check_ids(new)?;
    let body = json!({"issues": new});
    let what = "put the work items into the module";
    let write = Write {
        method: "POST",
        path: at.v1(&format!("modules/{module}/module-issues/")),
        body: Some(&body),
        what,
    };
    let is_done = |there: &[Id]| new.iter().all(|item| there.contains(item));
    match written::<Vec<Entry>>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            Ok(is_done(&items(at, "modules", module)?).then_some(()))
        }),
        Ok(there) if !is_done(&there.iter().map(|one| one.issue).collect::<Vec<_>>()) => {
            Err(PlaneError::NotFound("some of these work items"))
        }
        other => other.map(|_| ()),
    }
}

pub(crate) fn remove_from_module(at: &InProject, module: Id, item: Id) -> Result<(), PlaneError> {
    let path = at.v1(&format!("modules/{module}/module-issues/{item}/"));
    deleted(&at.http, path, MISSING, || {
        Ok(!items(at, "modules", module)?.contains(&item))
    })
}
