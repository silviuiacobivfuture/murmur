use serde::Deserialize;
use serde_json::json;

use super::{
    all, deleted,
    wire::{WireMember, role_number},
    written,
};
use crate::{Id, InProject, InWorkspace, Member, Membership, PlaneError, Role, http::Write};

const MISSING: &str = "this project or somebody with this ID";

pub(crate) fn of_workspace(at: &InWorkspace) -> Result<Vec<Member>, PlaneError> {
    let found = all::<WireMember>(&at.http, &at.v1("members-lite/"), "", "this workspace")?;
    Ok(found.into_iter().map(Into::into).collect())
}

pub(crate) fn of_project(at: &InProject) -> Result<Vec<Member>, PlaneError> {
    let path = at.v1("project-members-lite/");
    let found = all::<WireMember>(&at.http, &path, "", "this project")?;
    Ok(found.into_iter().map(Into::into).collect())
}

pub(crate) fn add(at: &InProject, user: Id, role: Role) -> Result<Membership, PlaneError> {
    #[derive(Deserialize)]
    struct Added {
        id: Id,
    }
    let old = Membership {
        id: None,
        is_new: false,
    };
    // Plane refuses somebody whom it has already, without a usable reason.
    let find = || Ok(of_project(at)?.into_iter().find(|one| one.user.id == user));
    if let Some(member) = find()? {
        return if !member.is_active {
            Err(PlaneError::Unsupported(
                "bring back somebody who was removed from a project",
            ))
        } else if member.role != role {
            Err(PlaneError::Unsupported("change the role of a member"))
        } else {
            Ok(old)
        };
    }
    let body = json!({"member": user, "role": role_number(role)});
    let what = "added them to the project";
    let write = Write {
        method: "POST",
        path: at.v1("project-members/"),
        body: Some(&body),
        what,
    };
    match written::<Added>(&at.http, &write, MISSING) {
        Err(PlaneError::Unsure(_)) => {
            super::settle(&at.http, what, || Ok(find()?.filter(|one| one.is_active))).map(|_| old)
        }
        other => other.map(|added| Membership {
            id: Some(added.id),
            is_new: true,
        }),
    }
}

pub(crate) fn remove(at: &InProject, membership: Id) -> Result<(), PlaneError> {
    // Whoever was removed is still there afterwards, so a lost answer stays unsure.
    let path = at.v1(&format!("project-members/{membership}/"));
    deleted(&at.http, path, MISSING, || Ok(false))
}
