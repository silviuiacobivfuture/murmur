//! What the Human has to know before this machine goes back to the version before.

use std::path::Path;

use murmur_cli::Env;
use murmur_proto::{Failure, plane_ends};
use serde_json::Value;

use super::murmur;
use crate::failure;

/// Names the rooms that lose Plane, and asks where somebody can answer. Without a daemon or a
/// terminal the way back stays open: it is there for a version that does not work.
pub(super) async fn warn(env: &mut Env, program: &Path, sure: bool) -> Result<(), Failure> {
    let Ok(status) = murmur_cli::status(env).await else {
        return Ok(());
    };
    let rooms = status.rooms.iter().filter(|room| room.has_plane);
    let rooms: Vec<_> = rooms.map(|room| room.name.to_string()).collect();
    let before = tokio::task::block_in_place(|| version_before(program));
    let Some(words) = plane_ends(&rooms, before.as_deref()) else {
        return Ok(());
    };
    env.note(&words);
    if sure || !env.can_ask() {
        return Ok(());
    }
    let agreed = env.confirm("Go back to the version before?", false);
    agreed.map_err(|error| failure(&error))
}

fn version_before(program: &Path) -> Option<String> {
    let files = murmur_update::installed_files(program).ok()?;
    let said = murmur(&files[0], &["version", "--json"])?;
    let said: Value = serde_json::from_slice(&said).ok()?;
    Some(said["version"].as_str()?.to_owned())
}
