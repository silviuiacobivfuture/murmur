//! Which Claudes somebody has open on this machine.

use std::{path::Path, process::Stdio};

use tokio::process::Command;

use super::{
    claude::{FindClaude, Listed, NOT_INHERITED, is_id, listed},
    run::run,
};
use crate::{DaemonError, RoleError};

/// A Claude that is open on this machine.
pub(crate) struct Open {
    pub(crate) claude_session: String,
    pub(crate) title: String,
    pub(crate) folder: String,
}

/// `claude` as the Human has it, but not as part of the Claude or the service from which
/// the daemon was started.
pub(crate) async fn claude_with(find: &FindClaude) -> Result<Command, DaemonError> {
    let find = find.clone();
    let found = tokio::task::spawn_blocking(move || find()).await;
    let program = found.ok().flatten().ok_or(RoleError::ClaudeMissing)?;
    let known = std::env::var_os("PATH").unwrap_or_default();
    // `claude` may need the Node that is beside it.
    let own = program.parent().map(Path::to_owned).into_iter();
    let path = std::env::join_paths(own.chain(std::env::split_paths(&known)));
    let mut claude = Command::new(&program);
    for name in NOT_INHERITED {
        claude.env_remove(name);
    }
    claude
        .env("PATH", path.map_err(|_| RoleError::ClaudeMissing)?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    Ok(claude)
}

/// Those that are open, whether they have to do with murmur or not. Needs less than
/// starting one, so it works on every system.
pub(crate) async fn open_ones(find: &FindClaude) -> Result<Vec<Open>, DaemonError> {
    let mut claude = claude_with(find).await?;
    claude.args(["agents", "--json", "--all"]);
    let all = listed(&run(claude).await?)?;
    Ok(all.into_iter().filter_map(Listed::open).collect())
}

impl Listed {
    /// Its session, name and folder, if somebody has it open.
    fn open(self) -> Option<Open> {
        let is_open = self.is_running() && is_id(&self.session_id);
        is_open.then(|| Open {
            claude_session: self.session_id,
            title: self.name.unwrap_or_default(),
            folder: self.cwd,
        })
    }
}
