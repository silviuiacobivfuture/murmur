//! The daemon, as setup starts it: once now, and at every login.

use std::time::Duration;

use murmur_client::ClientError;
use tokio::time::{Instant, sleep};

use crate::{CliError, Env, args, daemon::Daemon, service::Action, talk::or_interrupted};

pub async fn ensure(env: &mut Env, args: &args::Setup) -> Result<Daemon, CliError> {
    let missing = match Daemon::connect(env).await {
        Err(error @ CliError::Client(ClientError::NotRunning)) => error,
        result => return result,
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

/// Setup has already succeeded here, so a problem is shown but not returned.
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
