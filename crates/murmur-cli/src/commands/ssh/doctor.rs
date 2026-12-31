//! What `murmur doctor` says about opening this machine by SSH.

use murmur_proto::{Reply, Request, SshAsk, Status};

use crate::{Env, check::Check, daemon::Daemon, explain};

/// Nothing if the Human did not allow it here, since then nothing is missing.
pub async fn examine(env: &mut Env, status: &Status) -> Option<Check> {
    const NAME: &str = "SSH";
    let own = status.machines.iter().find(|one| one.is_this)?;
    let machine = own.name.clone();
    let request = Request::Ssh(SshAsk::Look { machine });
    let mut daemon = Daemon::connect(env).await.ok()?;
    let Ok(Reply::Ssh(info)) = daemon.request(env, &request).await else {
        return None;
    };
    if !info.allowed {
        return None;
    }
    if info.is_paused {
        const FOUND: &str = "paused, because the PIN of the room changed";
        const LOST: &str = "murmur does not open this machine by SSH";
        let fix = format!("murmur ssh {} --allow", info.machine);
        return Some(Check::warning(NAME, "proof.paused", FOUND, LOST, fix));
    }
    Some(match info.problem {
        Some(problem) => Check::warning(
            NAME,
            explain::find(&problem.code).map_or("ssh.failed", |known| known.code),
            problem.message,
            "murmur cannot open this machine by SSH with a key of its own",
            problem.fix,
        ),
        None => Check::ok(NAME, false, "murmur can open this machine from your others"),
    })
}
