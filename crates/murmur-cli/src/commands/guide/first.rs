//! The first agent: it starts in a folder that the Human names, and answers.

use std::{path::PathBuf, time::Duration};

use murmur_client::ClientError;
use murmur_core::Recipient;
use murmur_proto::{NewAgent, Request, Sender, SetupState, Status};
use tokio::time::timeout;

use super::{FLAG, choose, done, wait};
use crate::{
    CliError, Env,
    args::{self, AllowStart, Switch},
    check::Os,
    commands::{pin, send, setup_log::met, starting},
    daemon::{Daemon, this_machine},
};

const FIRST_WORDS: &str = "Say in one sentence what is in your folder.";
/// An agent that did not say a word until then probably waits for something.
const SILENT: Duration = Duration::from_secs(60);

/// Starts an agent on this machine, and goes on to its first answer.
pub(super) async fn start(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
) -> Result<(), CliError> {
    let Some(machine) = this_machine(status).cloned() else {
        return Err(CliError::UnexpectedReply);
    };
    env.concept(
        "Folder",
        "the agent works in it, and can read and change the files there.",
    );
    let here = env.folder.to_string_lossy().into_owned();
    let question = format!("Folder of the agent [{here}]: ");
    let typed = env.ask_line(&question, "a folder", FLAG)?;
    let folder = match typed.trim() {
        "" => env.folder.clone(),
        typed => env.absolute(&from_home(typed)),
    };
    // Without a desktop there is nothing that could open a window.
    let can_show = !matches!(env.host.os, Os::Linux(_)) || env.x11 || env.wayland;
    let window = (!can_show).then_some(false);
    let agent = NewAgent {
        folder: Some(folder.to_string_lossy().into_owned()),
        window,
        ..NewAgent::default()
    };
    let begun = starting::begin(env, daemon, (machine.clone(), agent.clone()), None).await;
    match begun {
        Err(error) if needs_yes(&error) => {
            if !allow(env, daemon, status, folder).await? {
                return Ok(());
            }
            starting::begin(env, daemon, (machine, agent), None).await?;
        }
        begun => {
            begun?;
        }
    }
    let status = daemon.status().await?;
    talk(env, daemon, &status).await
}

/// The shell does not see what is typed here, so it cannot put the home folder in.
fn from_home(typed: &str) -> PathBuf {
    let rest = match typed {
        "~" => Some(""),
        typed => typed.strip_prefix("~/"),
    };
    match (rest, std::env::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ => typed.into(),
    }
}

fn needs_yes(error: &CliError) -> bool {
    let CliError::Client(ClientError::Refused(failure)) = error else {
        return false;
    };
    ["start.not_allowed", "start.pin_needed"].contains(&failure.code.as_str())
}

/// The same yes as `murmur agents allow-start`, with its terms. Whether there is one now.
async fn allow(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
    folder: PathBuf,
) -> Result<bool, CliError> {
    env.note("\nmurmur starts agents on this machine only after you allowed it.");
    if !status.pin_set {
        env.note(
            "That needs a PIN. It proves that you decide, and not a program. Without a PIN, \
             open Claude Code yourself and type `/murmur` there.",
        );
        if !env.agree("Set a PIN now?", true, FLAG)? {
            return Ok(false);
        }
        pin::run(env, args::Pin::Set).await?;
    }
    let yes = AllowStart {
        allowed: Some(Switch::On),
        on: None,
        folders: vec![folder],
        any_folder: false,
    };
    starting::allow(env, daemon, status, yes).await?;
    Ok(true)
}

pub(super) async fn talk(
    env: &mut Env,
    daemon: &mut Daemon,
    status: &Status,
) -> Result<(), CliError> {
    let to = match (&status.lead, status.settings.agents.as_slice()) {
        (Some(lead), _) => lead.clone(),
        (None, [only]) => only.agent.clone(),
        (None, _) => choose(env, status, "Who gets the message?")?,
    };
    let prompt = format!("Your message to {to} [{FIRST_WORDS}] ");
    let text = env.ask_line(&prompt, "a message", FLAG)?;
    let text = match text.trim() {
        "" => FIRST_WORDS.into(),
        text => text.to_owned(),
    };
    let request = Request::Send {
        from: Sender::User,
        to: Recipient::Agent(to.clone()),
        text,
        files: Vec::new(),
        reply_to: None,
        why: String::new(),
        next: String::new(),
        together: true,
    };
    send::deliver(env, daemon, &request).await?;
    let waiting = format!("Waiting for the answer of {to}. Ctrl+C stops");
    let has_talked = |status: &Status| status.guide.as_ref().is_some_and(|guide| guide.talked);
    let soon = timeout(SILENT, wait(env, daemon, &waiting, has_talked)).await;
    if let Ok(result) = soon {
        result?;
    } else {
        met(env, SetupState::Silent);
        let words = SetupState::Silent.words();
        env.note(&format!("{} {} {}", words.what, words.why, words.fix));
        wait(env, daemon, &waiting, has_talked).await?;
    }
    done(env, "The answer came. `murmur history` shows it.");
    Ok(())
}
