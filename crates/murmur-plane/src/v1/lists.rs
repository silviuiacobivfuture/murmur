//! What a workspace and a project consist of.

use serde::de::DeserializeOwned;

use super::{
    all,
    wire::{PROJECT, WireCycle, WireLabel, WireModule, WireProject, WireState},
};
use crate::{Cycle, InProject, InWorkspace, Label, Module, PlaneError, Project, State};

fn read<Wire, T>(at: &InProject, list: &str, query: &str) -> Result<Vec<T>, PlaneError>
where
    Wire: DeserializeOwned + Into<T>,
{
    let found = all::<Wire>(&at.http, &at.v1(list), query, "this project")?;
    Ok(found.into_iter().map(Into::into).collect())
}

pub(crate) fn projects(at: &InWorkspace) -> Result<Vec<Project>, PlaneError> {
    let query = format!("&order_by=created_at&fields={PROJECT}");
    let found = all::<WireProject>(&at.http, &at.v1("projects/"), &query, "this workspace")?;
    Ok(found.into_iter().map(Into::into).collect())
}

pub(crate) fn project(at: &InProject) -> Result<Project, PlaneError> {
    let path = at.v1(&format!("?fields={PROJECT}"));
    let found = at.http.get_json::<WireProject>(&path, "this project")?;
    Ok(found.into())
}

pub(crate) fn states(at: &InProject) -> Result<Vec<State>, PlaneError> {
    let fields = "&fields=id,name,group,default,sequence";
    let mut found = read::<WireState, State>(at, "states/", fields)?;
    found.sort_by(|a, b| a.order.total_cmp(&b.order));
    Ok(found)
}

pub(crate) fn labels(at: &InProject) -> Result<Vec<Label>, PlaneError> {
    read::<WireLabel, _>(at, "labels/", "&fields=id,name,color")
}

pub(crate) fn modules(at: &InProject) -> Result<Vec<Module>, PlaneError> {
    read::<WireModule, _>(at, "modules-lite/", "")
}

pub(crate) fn cycles(at: &InProject) -> Result<Vec<Cycle>, PlaneError> {
    read::<WireCycle, _>(at, "cycles-lite/", "")
}
