//! Version 1 of the API as Plane Community 1.4.1 has it. Its documentation is about
//! newer versions, so this follows what that version does.
//!
//! Everything about addresses, fields and quirks of version 1 is in this folder. The
//! types outside do not know it, so that version 2 can get a folder beside it.

pub(crate) mod check;
pub(crate) mod comments;
pub(crate) mod history;
pub(crate) mod items;
pub(crate) mod labels;
pub(crate) mod links;
pub(crate) mod lists;
pub(crate) mod marks;
pub(crate) mod members;
pub(crate) mod modules;
mod wire;

use serde::{Deserialize, de::DeserializeOwned};

use crate::{
    Id, InProject, InWorkspace, PlaneError,
    http::{Answer, Http, Write},
};

/// The most that Plane puts into one page.
const PAGE: usize = 1000;
/// No list in Plane is longer than this many pages; a server that never comes to
/// an end is stopped here.
const PAGES: usize = 200;

#[derive(Deserialize)]
struct Page<T> {
    results: Vec<T>,
    #[serde(default)]
    next_page_results: bool,
    #[serde(default)]
    total_count: usize,
}

impl InWorkspace {
    fn v1(&self, rest: &str) -> String {
        format!("/api/v1/workspaces/{}/{rest}", self.slug)
    }
}

impl InProject {
    fn v1(&self, rest: &str) -> String {
        format!(
            "/api/v1/workspaces/{}/projects/{}/{rest}",
            self.slug, self.id
        )
    }

    fn v1_item(&self, item: Id, rest: &str) -> String {
        self.v1(&format!("work-items/{item}/{rest}"))
    }
}

fn page<T: DeserializeOwned>(
    http: &Http,
    path: &str,
    query: &str,
    size: usize,
    number: usize,
    what: &'static str,
) -> Result<Page<T>, PlaneError> {
    let path = format!("{path}?per_page={size}&cursor={size}:{number}:0{query}");
    http.get_json(&path, what)
}

/// All pages of a list that hardly changes.
fn all<T: DeserializeOwned>(
    http: &Http,
    path: &str,
    query: &str,
    what: &'static str,
) -> Result<Vec<T>, PlaneError> {
    let mut found = Vec::new();
    for number in 0..PAGES {
        let page = page::<T>(http, path, query, PAGE, number, what)?;
        let is_last = !page.next_page_results || page.results.is_empty();
        found.extend(page.results);
        if is_last {
            return Ok(found);
        }
    }
    Err(PlaneError::Broken {
        reason: "a list does not end".into(),
    })
}

/// Sends a change and reads its answer. The change was made if only its answer
/// cannot be read, so that counts as lost.
fn written<T: DeserializeOwned>(
    http: &Http,
    write: &Write<'_>,
    missing: &'static str,
) -> Result<T, PlaneError> {
    let answer = http.good(http.write(write)?, missing)?;
    http.json(&answer)
        .map_err(|_| PlaneError::Unsure(write.what))
}

/// Deletes something. `is_gone` looks after a lost answer whether it worked.
fn deleted(
    http: &Http,
    path: String,
    missing: &'static str,
    is_gone: impl Fn() -> Result<bool, PlaneError>,
) -> Result<(), PlaneError> {
    let write = Write {
        method: "DELETE",
        path,
        body: None,
        what: "deleted it",
    };
    match http.write(&write) {
        Ok(answer) => http.good(answer, missing).map(|_| ()),
        Err(PlaneError::Unsure(_)) if matches!(is_gone(), Ok(true)) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Looks several times for something that a change with a lost answer should have
/// made, because the server may still be working on it.
fn settle<T>(
    http: &Http,
    what: &'static str,
    find: impl Fn() -> Result<Option<T>, PlaneError>,
) -> Result<T, PlaneError> {
    let mut pause = http.limits.pause;
    for _ in 0..3 {
        std::thread::sleep(pause);
        pause *= 2;
        match find() {
            Ok(Some(found)) => return Ok(found),
            Ok(None) => {}
            Err(_) => break,
        }
    }
    Err(PlaneError::Unsure(what))
}

/// The ID in the answer to something that exists already.
fn existing(http: &Http, answer: &Answer) -> Option<Id> {
    #[derive(Deserialize)]
    struct Existing {
        id: Id,
    }
    http.json::<Existing>(answer).ok().map(|found| found.id)
}
