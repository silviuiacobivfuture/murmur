//! The daemon, as setup starts it: once now, and at every login.

use std::time::Duration;

use murmur_client::ClientError;
use murmur_proto::SetupState;
use tokio::time::{Instant, sleep};

use super::{doctor, setup_log::met};
use crate::{
    CliError, Env, args, check::Repair, daemon::Daemon, service::Action, talk::or_interrupted,
};

pub async fn ensure(env: &mut Env, args: &args::Setup) -> Result<Daemon, CliError> {
    let missing = match Daemon::connect(env).await {
        Err(error @ CliError::Client(ClientError::NotRunning)) => error,
        Err(error) => return Err(error),
        Ok(daemon) => return current(env, daemon, args).await,
    };
    let (question, action) = if args.no_autostart {
        ("murmur is not running. Start it now?", Action::Start)
    } else {
        (
            "murmur is not running. Start it now and at every login?",
            Action::Enable,
        )
    };
    if !args.yes.yes {
        if !env.can_ask() {
            return Err(missing);
        }
        const ABOUT: &str = "murmur works quietly in the background, so that messages and clips \
                             arrive even when no window is open.";
        match env.has_plan() {
            true => env.note(ABOUT),
            false => env.part("Background service", ABOUT),
        }
        env.weigh(
            &["Messages, clips and agents on this machine work without you starting anything."],
            &["One more small program runs all the time (about 20 MB of memory)."],
            "yes. `murmur service disable` turns it off again.",
        );
        if !env.agree(question, true, "--yes")? {
            return Err(CliError::Declined);
        }
    }
    env.service.apply(action, env.system.as_mut())?;
    if env.draws() {
        env.busy("Starting murmur");
    }
    or_interrupted(wait(env)).await
}

/// murmur runs already. After an update by hand it can be the version from before, which
/// does not know the same steps.
async fn current(
    env: &mut Env,
    mut daemon: Daemon,
    args: &args::Setup,
) -> Result<Daemon, CliError> {
    let version = daemon.status().await?.version;
    if !is_older(&version, env!("CARGO_PKG_VERSION")) {
        if env.has_plan() {
            met(env, SetupState::RunsAlready);
            env.note(SetupState::RunsAlready.words().what);
        }
        return Ok(daemon);
    }
    met(env, SetupState::OldVersion);
    let words = SetupState::OldVersion.words();
    env.note(&format!("\n{} {}", words.what, words.why));
    let question = "Start murmur again now, in the new version?";
    let is_wanted = match args.yes.yes {
        true => true,
        false => env.can_ask() && env.agree(question, true, "--yes")?,
    };
    if is_wanted {
        match doctor::apply(env, Repair::RestartService).await {
            Ok(()) => return wait(env).await,
            Err(error) => env.warn(&error.failure()),
        }
    }
    env.note(words.fix);
    Ok(daemon)
}

fn is_older(version: &str, than: &str) -> bool {
    let numbers = |text: &str| -> Option<Vec<u32>> {
        let parts = text.split('-').next()?.split('.');
        parts.map(|part| part.parse().ok()).collect()
    };
    match (numbers(version), numbers(than)) {
        (Some(version), Some(than)) => version < than,
        // Nobody knows which one is newer.
        _ => false,
    }
}

/// Waits for a daemon that was just started.
pub async fn wait(env: &Env) -> Result<Daemon, CliError> {
    let deadline = Instant::now() + env.start_timeout;
    loop {
        match Daemon::connect(env).await {
            Err(CliError::Client(ClientError::NotRunning)) if Instant::now() < deadline => {
                sleep(Duration::from_millis(100)).await;
            }
            result => return result,
        }
    }
}

/// murmur runs here already, so a problem is shown but not returned.
pub fn autostart(env: &mut Env, args: &args::Setup) -> Result<(), CliError> {
    if args.no_autostart {
        return Ok(());
    }
    let result = env.service.state(env.system.as_mut());
    let result = match result {
        Ok(state) if state.enabled => Ok(()),
        Ok(_) if args.yes.yes => env.service.apply(Action::Enable, env.system.as_mut()),
        Ok(_) if env.can_ask() => {
            if env.agree("Start murmur at every login?", true, "--yes")? {
                env.service.apply(Action::Enable, env.system.as_mut())
            } else {
                Ok(())
            }
        }
        Ok(_) => {
            env.note(
                "murmur does not start at login yet. Run `murmur service enable` to change that.",
            );
            Ok(())
        }
        Err(error) => Err(error),
    };
    if let Err(error) = result {
        env.warn(&error.failure());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_older_version_is_started_again() {
        for (version, is_old) in [
            ("0.9.9", true),
            ("0.10.0", false),
            ("0.10.1", false),
            ("1.0.0", false),
            ("0.2", true),
            ("new", false),
            ("", false),
        ] {
            assert_eq!(is_older(version, "0.10.0"), is_old, "{version}");
        }
    }
}
