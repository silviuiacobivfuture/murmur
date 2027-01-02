//! Signs in to a net, after the Human said yes to the exact command.

use std::time::Duration;

use murmur_tailnet::{Login, Progress, TAILSCALE_SERVER, TailnetError};

use super::{install, server::Server};
use crate::{
    CliError, Env,
    check::Os,
    interrupt::Interrupt,
    look::{Tone, duration},
    text::{WHOLE, clean},
};

/// Someone may have to ask an administrator meanwhile.
const LIMIT: Duration = Duration::from_secs(10 * 60);

const LEAVING: &str = "Tailscale uses one network at a time. Everything that goes through the \
                       current one stops: SSH, remote desktops, and murmur's connections to other \
                       machines. It stays saved, and `tailscale switch` goes back to it.";

pub fn needs_sudo(env: &mut Env) -> bool {
    matches!(env.host.os, Os::Linux(_)) && !install::is_root(env)
}

/// Shows a command that murmur would run, on a line of its own.
pub fn would_run(env: &mut Env, command: &str) {
    let command = env.err_look().paint(Tone::Code, command);
    env.note(&format!(
        "murmur can do this for you. It would run exactly this:\n\n{WHOLE}    {command}\n"
    ));
}

/// Returns whether this machine is signed in now. With `leaves` it is on another net, and
/// a login that does not finish brings that one back.
pub async fn offer(env: &mut Env, server: &Server, leaves: bool) -> Result<bool, CliError> {
    let sudo = needs_sudo(env);
    let login = Login {
        server: server.url.clone(),
        operator: if sudo { operator(env, leaves)? } else { None },
        limit: LIMIT,
    };
    let helper = if sudo { "sudo " } else { "" };
    let program = env.tailnet.program_name();
    would_run(
        env,
        &format!("{helper}{program} {}", login.arguments().join(" ")),
    );
    if leaves {
        env.note(LEAVING);
    }
    if sudo {
        env.note("This needs administrator rights. sudo may ask for your password.");
    }
    let question = format!("Sign in to {} now?", server.url);
    if !env.agree(&question, false, "a terminal")? {
        return Ok(false);
    }
    let client = match sudo {
        true => env.tailnet.through(&env.sudo),
        false => env.tailnet.clone(),
    };
    // Found out first: without it there would be no way back.
    let before = if leaves {
        let profiles = client.profiles().await?;
        profiles.into_iter().find(|p| p.selected).map(|p| p.id)
    } else {
        None
    };
    env.note(&format!("\nSigning in to {} ...", server.url));
    let interrupt = Interrupt::watch().map_err(|error| CliError::Input(error.to_string()))?;
    let result = tokio::select! {
        result = client.login(&login, |step| show(env, server, &step)) => result,
        () = interrupt.received() => Err(TailnetError::LoginCancelled),
    };
    let Err(error) = result else {
        install::settle(env).await;
        return Ok(true);
    };
    if let Some(id) = before {
        env.note("The login did not finish. Switching back to the network from before ...");
        match client.switch(&id).await {
            // It was off before, too.
            Ok(()) | Err(TailnetError::NotConnected(_)) => {}
            Err(problem) => {
                env.warn(&CliError::from(problem).failure());
                env.note(&format!(
                    "Run this yourself: {helper}tailscale switch {}",
                    clean(&id)
                ));
            }
        }
    }
    Err(error.into())
}

fn show(env: &mut Env, server: &Server, step: &Progress) {
    match step {
        Progress::Visit(url) => {
            env.note(&format!(
                "\nOpen this address in a browser, on any device, and sign in:\n\n  {}\n",
                clean(url)
            ));
            if server.url != TAILSCALE_SERVER {
                env.note(
                    "If the page shows a command instead, the person who runs the server must \
                     enter it there.",
                );
            }
            env.note(&format!(
                "Waiting for up to {}. Ctrl+C stops.",
                duration(LIMIT.as_secs())
            ));
        }
        Progress::Approve(url) => env.note(&format!(
            "\nAn administrator of the network must approve this machine:\n\n  {}\n",
            clean(url)
        )),
        Progress::Waiting(time) => env.note(&format!(
            "Still waiting ({} of {}).",
            duration(time.as_secs()),
            duration(LIMIT.as_secs())
        )),
    }
}

/// Asks who may control Tailscale without root in the new network.
fn operator(env: &mut Env, several: bool) -> Result<Option<String>, CliError> {
    let ran = env.system.run("id", &["-un"]);
    let name = ran.map_or(String::new(), |ran| ran.stdout.trim().to_owned());
    if name.is_empty() {
        return Ok(None);
    }
    env.part(
        "Control without sudo (optional)",
        "On Linux only root can change Tailscale, unless one account is named its operator.",
    );
    env.weigh(
        &["murmur can list and switch your networks without asking for an administrator."],
        &[
            "Every program that runs as you, agents included, can then change Tailscale, switch \
             networks or disconnect this machine.",
        ],
        if several {
            "yes, since this machine has more than one network."
        } else {
            "no, unless you want to use more than one network. You can change it later."
        },
    );
    let question = format!("Let {} control Tailscale without sudo?", clean(&name));
    Ok(env.agree(&question, several, "a terminal")?.then_some(name))
}
