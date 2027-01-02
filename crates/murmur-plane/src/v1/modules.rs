//! Modules: making one, and saying where it is.

use serde_json::{Value, json};

use super::{existing, lists, settle, wire::WireModule, written};
use crate::{
    Created, Id, InProject, Module, NewModule, PlaneError,
    http::Write,
    write::{check_external, check_name},
};

const MISSING: &str = "this module or project";

fn get(at: &InProject, id: Id) -> Result<Module, PlaneError> {
    let path = at.v1(&format!("modules/{id}/"));
    at.http
        .get_json::<WireModule>(&path, MISSING)
        .map(Into::into)
}

/// The one that has this name, among those that are not archived.
fn named(at: &InProject, name: &str) -> Result<Option<Module>, PlaneError> {
    let all = lists::modules(at)?;
    Ok(all.into_iter().find(|module| module.name == name.trim()))
}

/// Names are unique in a project. If one has the name or the external ID already, it is
/// that one.
pub(crate) fn create(at: &InProject, new: &NewModule) -> Result<Created<Module>, PlaneError> {
    check_name(&new.name)?;
    check_external(Some(&new.external))?;
    let mut body = json!({
        "name": new.name.trim(),
        "status": new.status,
        "external_source": new.external.source,
        "external_id": new.external.id,
    });
    if let Some(target) = new.target {
        body["target_date"] = json!(target);
    }
    let what = "created the module";
    let write = Write {
        method: "POST",
        path: at.v1("modules/"),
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
                .ok_or(PlaneError::Conflict("a module with this ID exists"))?;
            return get(at, id).map(found);
        }
        // Plane says with this that the name is taken, and also that it takes no modules.
        if answer.status == 400
            && let Some(module) = named(at, &new.name)?
        {
            return Ok(found(module));
        }
        let answer = at.http.good(answer, MISSING)?;
        let module = at.http.json::<WireModule>(&answer);
        let value = module.map_err(|_| PlaneError::Unsure(what))?.into();
        Ok(Created {
            value,
            is_new: true,
        })
    });
    match made {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || named(at, &new.name)).map(found),
        other => other,
    }
}

pub(crate) fn set_status(at: &InProject, id: Id, status: &str) -> Result<Module, PlaneError> {
    let body: Value = json!({"status": status});
    let what = "changed the module";
    let write = Write {
        method: "PATCH",
        path: at.v1(&format!("modules/{id}/")),
        body: Some(&body),
        what,
    };
    match written::<WireModule>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            get(at, id).map(|module| Some(module).filter(|module| module.status == status))
        }),
        other => other.map(Into::into),
    }
}
