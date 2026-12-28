use serde_json::json;

use super::{
    all as all_pages, deleted, existing, settle,
    wire::{COMMENT, WireComment},
    written,
};
use crate::{
    Comment, Created, External, Id, InProject, PlaneError,
    http::Write,
    write::{check_external, check_html},
};

const MISSING: &str = "this comment or work item";

pub(crate) fn all(at: &InProject, item: Id) -> Result<Vec<Comment>, PlaneError> {
    let path = at.v1_item(item, "comments/");
    let query = format!("&fields={COMMENT}");
    let found = all_pages::<WireComment>(&at.http, &path, &query, "this work item")?;
    let mut found: Vec<Comment> = found.into_iter().map(Into::into).collect();
    found.sort_by_key(|comment| (comment.created, comment.id));
    found.dedup_by_key(|comment| comment.id);
    Ok(found)
}

fn get(at: &InProject, item: Id, id: Id) -> Result<Comment, PlaneError> {
    let path = at.v1_item(item, &format!("comments/{id}/?fields={COMMENT}"));
    at.http
        .get_json::<WireComment>(&path, MISSING)
        .map(Into::into)
}

pub(crate) fn create(
    at: &InProject,
    item: Id,
    html: &str,
    external: Option<&External>,
) -> Result<Created<Comment>, PlaneError> {
    check_html(html)?;
    check_external(external)?;
    let mut body = json!({"comment_html": html});
    if let Some(external) = external {
        body = json!({
            "comment_html": html,
            "external_source": external.source,
            "external_id": external.id,
        });
    }
    let what = "wrote the comment";
    let write = Write {
        method: "POST",
        path: at.v1_item(item, "comments/"),
        body: Some(&body),
        what,
    };
    let found = |value| Created {
        value,
        is_new: false,
    };
    let made = at.http.write(&write).and_then(|answer| {
        if answer.status == 409 {
            // The external ID counts for the whole project.
            let elsewhere = "a comment on another work item has this external ID";
            let id = existing(&at.http, &answer).ok_or(PlaneError::Conflict(elsewhere))?;
            return match get(at, item, id) {
                Err(PlaneError::NotFound(_)) => Err(PlaneError::Conflict(elsewhere)),
                other => other.map(found),
            };
        }
        let answer = at.http.good(answer, "this work item")?;
        let comment = at.http.json::<WireComment>(&answer);
        let value = comment.map_err(|_| PlaneError::Unsure(what))?.into();
        Ok(Created {
            value,
            is_new: true,
        })
    });
    match (made, external) {
        (Err(PlaneError::Unsure(_)), Some(external)) => settle(&at.http, what, || {
            let all = all(at, item)?;
            Ok(all
                .into_iter()
                .find(|one| one.external.as_ref() == Some(external)))
        })
        .map(found),
        (other, _) => other,
    }
}

pub(crate) fn change(at: &InProject, item: Id, id: Id, html: &str) -> Result<Comment, PlaneError> {
    check_html(html)?;
    let body = json!({"comment_html": html});
    let what = "changed the comment";
    let write = Write {
        method: "PATCH",
        path: at.v1_item(item, &format!("comments/{id}/")),
        body: Some(&body),
        what,
    };
    match written::<WireComment>(&at.http, &write, MISSING) {
        // Version 1 stores the HTML of a comment as it was sent.
        Err(PlaneError::Unsure(_)) => settle(&at.http, what, || {
            get(at, item, id).map(|comment| Some(comment).filter(|one| one.text.html == html))
        }),
        other => other.map(Into::into),
    }
}

pub(crate) fn delete(at: &InProject, item: Id, id: Id) -> Result<(), PlaneError> {
    let path = at.v1_item(item, &format!("comments/{id}/"));
    deleted(&at.http, path, MISSING, || {
        Ok(matches!(get(at, item, id), Err(PlaneError::NotFound(_))))
    })
}
