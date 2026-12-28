use serde_json::{Value, json};

use super::{deleted, existing, lists, settle, wire::WireLabel, written};
use crate::{Created, Id, InProject, Label, PlaneError, http::Write, write::check_name};

const MISSING: &str = "this label or project";

fn get(at: &InProject, id: Id) -> Result<Label, PlaneError> {
    let path = at.v1(&format!("labels/{id}/"));
    at.http
        .get_json::<WireLabel>(&path, MISSING)
        .map(Into::into)
}

fn body(name: &str, color: &str) -> Result<Value, PlaneError> {
    check_name(name)?;
    let is_color = color
        .strip_prefix('#')
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()));
    if !is_color {
        return Err(PlaneError::Input("a color looks like #3f76ff"));
    }
    Ok(json!({"name": name.trim(), "color": color}))
}

pub(crate) fn create(
    at: &InProject,
    name: &str,
    color: &str,
) -> Result<Created<Label>, PlaneError> {
    let body = body(name, color)?;
    let what = "created the label";
    let write = Write {
        method: "POST",
        path: at.v1("labels/"),
        body: Some(&body),
        what,
    };
    let found = |value| Created {
        value,
        is_new: false,
    };
    let made = at.http.write(&write).and_then(|answer| {
        if answer.status == 409 {
            let id = existing(&at.http, &answer)
                .ok_or(PlaneError::Conflict("a label with this name exists"))?;
            return get(at, id).map(found);
        }
        let answer = at.http.good(answer, MISSING)?;
        let label = at.http.json::<WireLabel>(&answer);
        let value = label.map_err(|_| PlaneError::Unsure(what))?.into();
        Ok(Created {
            value,
            is_new: true,
        })
    });
    match made {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            let all = lists::labels(at)?;
            Ok(all.into_iter().find(|label| label.name == name.trim()))
        })
        .map(found),
        other => other,
    }
}

pub(crate) fn change(at: &InProject, id: Id, name: &str, color: &str) -> Result<Label, PlaneError> {
    let body = body(name, color)?;
    let what = "changed the label";
    let write = Write {
        method: "PATCH",
        path: at.v1(&format!("labels/{id}/")),
        body: Some(&body),
        what,
    };
    match written::<WireLabel>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            let is_changed = |label: &Label| label.name == name.trim() && label.color == color;
            get(at, id).map(|label| Some(label).filter(is_changed))
        }),
        other => other.map(Into::into),
    }
}

pub(crate) fn delete(at: &InProject, id: Id) -> Result<(), PlaneError> {
    let path = at.v1(&format!("labels/{id}/"));
    deleted(&at.http, path, MISSING, || {
        Ok(matches!(get(at, id), Err(PlaneError::NotFound(_))))
    })
}
