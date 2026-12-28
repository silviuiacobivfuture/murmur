//! What is at the address, and whether the key fits.

use serde::Deserialize;
use serde_json::Value;

use super::wire::WireUser;
use crate::{
    Api, InWorkspace, PlaneError, Server, User,
    http::{Answer, Http},
    text::line,
};

const ME: &str = "/api/v1/users/me/";
const ME_V2: &str = "/api/v2/users/me/";
/// The first one with short lists of members.
const NEEDED: (u64, u64) = (1, 4);
const NEEDED_TEXT: &str = "1.4";

#[derive(Deserialize)]
struct Instances {
    instance: Option<Instance>,
}

/// What the server tells everybody about itself.
#[derive(Default, Deserialize)]
struct Instance {
    edition: Option<String>,
    current_version: Option<String>,
}

fn is_object(answer: &Answer) -> bool {
    matches!(serde_json::from_slice(&answer.body), Ok(Value::Object(_)))
}

/// Whether an API answers here that only wants a key.
fn wants_key(http: &Http, path: &str) -> Result<bool, PlaneError> {
    let answer = http.get_open(path)?;
    if (300..400).contains(&answer.status) {
        http.good(answer, "")?;
        return Ok(false);
    }
    Ok(matches!(answer.status, 401 | 403) && is_object(&answer))
}

fn is_too_old(version: &str) -> bool {
    let mut parts = version
        .trim_start_matches('v')
        .split('.')
        .map_while(|part| part.parse().ok());
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => (major, minor) < NEEDED,
        _ => false,
    }
}

pub(crate) fn server(http: &Http) -> Result<Server, PlaneError> {
    let not_plane = || PlaneError::NotPlane {
        address: http.address.to_string(),
    };
    let answer = http.get_open("/api/instances/")?;
    if (300..400).contains(&answer.status) {
        http.good(answer, "")?;
        return Err(not_plane());
    }
    let instance = http
        .json::<Instances>(&answer)
        .ok()
        .filter(|_| answer.status == 200)
        .and_then(|found| found.instance);
    if !wants_key(http, ME)? {
        return Err(if wants_key(http, ME_V2)? {
            PlaneError::OnlyV2
        } else {
            match instance {
                Some(found) => too_old(&found),
                None => not_plane(),
            }
        });
    }
    let instance = instance.unwrap_or_default();
    let is_community = instance.edition.as_deref() == Some("PLANE_COMMUNITY");
    if is_community && instance.current_version.as_deref().is_some_and(is_too_old) {
        return Err(too_old(&instance));
    }
    let shown = |text: Option<String>| text.map(|text| line(&text, 50)).filter(|t| !t.is_empty());
    Ok(Server {
        api: Api::V1,
        me: me(http)?,
        edition: shown(instance.edition),
        version: shown(instance.current_version),
    })
}

fn too_old(instance: &Instance) -> PlaneError {
    let version = instance.current_version.as_deref().unwrap_or("unknown");
    PlaneError::TooOld {
        found: format!("version {}", line(version, 50)),
        needed: NEEDED_TEXT,
    }
}

pub(crate) fn me(http: &Http) -> Result<User, PlaneError> {
    match http.get_json::<WireUser>(ME, "version 1 of its API") {
        // Only the key can be wrong here, whatever reason is given.
        Err(PlaneError::Forbidden { .. }) => Err(PlaneError::WrongKey),
        other => other.map(User::from),
    }
}

pub(crate) fn workspace(at: &InWorkspace) -> Result<(), PlaneError> {
    let path = at.v1("projects/?per_page=1&fields=id");
    match at.http.get_json::<Value>(&path, "this workspace") {
        // It is the same for a workspace that does not exist.
        Err(PlaneError::Forbidden { .. } | PlaneError::NotFound(_)) => {
            Err(PlaneError::NoWorkspace(at.slug.clone()))
        }
        other => other.map(|_| ()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_compared() {
        for old in ["1.3.9", "v0.24.0", "1.3"] {
            assert!(is_too_old(old), "{old}");
        }
        for fine in ["1.4.0", "v1.4.1", "1.10.0", "2.0", "", "latest"] {
            assert!(!is_too_old(fine), "{fine}");
        }
    }
}
