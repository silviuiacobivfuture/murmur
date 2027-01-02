//! Step 1 of setup: this machine is on the net. A person installs Tailscale, signs in and
//! chooses the net. murmur says what is missing and the exact command, and goes on by
//! itself once it is done.

mod server;

use std::time::Duration;

use murmur_core::Diagnostic;
use murmur_proto::SetupState;
use murmur_tailnet::{TAILSCALE_SERVER, TailnetError};
use server::Server;
use tokio::time::{Instant, sleep};

use super::setup_log::met;
use crate::{
    CliError, Env,
    look::Tone,
    talk::or_interrupted,
    text::{WHOLE, clean},
};

const PAUSE: Duration = Duration::from_secs(1);

/// What there is now.
#[derive(Debug, PartialEq, Eq)]
struct Found {
    /// `None` for an answer of Tailscale that murmur cannot read.
    state: Option<SetupState>,
    /// The name of the net, if there is one.
    name: String,
}

/// `wanted` is the address of a server given as an option. With `waits`, a person is there
/// who can do what is missing. Otherwise the checks that follow report it.
pub async fn ready(
    env: &mut Env,
    wanted: Option<&str>,
    waits: bool,
) -> Result<Option<SetupState>, CliError> {
    let wanted = wanted.map(server::parse).transpose()?;
    let end = Instant::now() + env.net_patience;
    let mut told = None;
    loop {
        let found = look(env, wanted.as_ref()).await;
        let Some(state) = found.state else {
            return Ok(None);
        };
        let is_new = told.replace(state) != Some(state);
        if is_new {
            met(env, state);
        }
        if state.is_on_net() {
            there(env, &found, state);
            return Ok(Some(state));
        }
        if !waits {
            // The checks see only whether there is a net, and not which one.
            if state == SetupState::OtherNet {
                say(env, &found, state, wanted.as_ref());
                return Err(CliError::Requirements);
            }
            return Ok(Some(state));
        }
        if is_new {
            say(env, &found, state, wanted.as_ref());
            env.busy("Waiting until this is done. murmur then goes on by itself. Ctrl+C stops");
        }
        if Instant::now() >= end {
            env.note("Nothing changed for a while, so murmur does not wait any longer.");
            return Err(CliError::Requirements);
        }
        or_interrupted(async {
            sleep(PAUSE).await;
            Ok(())
        })
        .await?;
    }
}

async fn look(env: &Env, wanted: Option<&Server>) -> Found {
    let nowhere = |state| Found {
        state,
        name: String::new(),
    };
    let status = match env.tailnet.status().await {
        Ok(status) => status,
        Err(error) => {
            let state = match &error {
                TailnetError::NotConnected(state) => state.as_str(),
                _ => "",
            };
            return nowhere(SetupState::of_net(error.code(), state));
        }
    };
    let name = clean(&status.tailnet);
    if let Some(wanted) = wanted
        && let Ok(server) = env.tailnet.control_url().await
        && server != wanted.url
    {
        let place = match server.as_str() {
            TAILSCALE_SERVER => "on Tailscale's own servers".into(),
            server => format!("on the server {}", clean(server)),
        };
        return Found {
            state: Some(SetupState::OtherNet),
            name: format!("{name} {place}").trim_start().into(),
        };
    }
    Found {
        state: Some(match status.this.online {
            true => SetupState::OnNet,
            false => SetupState::NoInternet,
        }),
        name,
    }
}

fn there(env: &mut Env, found: &Found, state: SetupState) {
    let words = state.words();
    if state == SetupState::NoInternet {
        return env.note(&format!("\n{} {} {}", words.what, words.why, words.fix));
    }
    env.note(&match found.name.as_str() {
        "" => words.what.into(),
        name => format!("{} Its name is {name}.", words.what),
    });
}

/// What it is, why, and what to do, with the command on a line of its own.
fn say(env: &mut Env, found: &Found, state: SetupState, wanted: Option<&Server>) {
    let words = state.words();
    let what = match state {
        SetupState::OtherNet => format!("{} It is {}.", words.what, found.name),
        _ => words.what.to_owned(),
    };
    env.part(what.trim_end_matches('.'), words.why);
    env.note(words.fix);
    if let Some(command) = command(env, state, wanted) {
        let command = env.err_look().paint(Tone::Code, &command);
        env.note(&format!("\n{WHOLE}    {command}\n"));
    }
    match (state, wanted) {
        (SetupState::SignedOut, None) => env.note(
            "For a private server, such as Headscale, add `--login-server=` and its address.",
        ),
        (_, Some(server)) if !server.encrypted => env.note(
            "Warning: the address of this server uses http, which is not encrypted. Others on \
             the way can then read the login, and add machines to your net.",
        ),
        _ => {}
    }
}

fn command(env: &Env, state: SetupState, wanted: Option<&Server>) -> Option<String> {
    let host = &env.host;
    Some(match state {
        SetupState::NoTailscale => host.install(crate::check::Tool::Tailscale),
        SetupState::TailscaleDown => host.start_tailscale().into(),
        SetupState::TailscaleOff => host.turn_on_tailscale().into(),
        SetupState::SignedOut | SetupState::OtherNet => {
            host.sign_in(wanted.map(|server| server.url.as_str()))
        }
        SetupState::NoRights => "sudo tailscale set --operator=$USER".into(),
        _ => return None,
    })
}
