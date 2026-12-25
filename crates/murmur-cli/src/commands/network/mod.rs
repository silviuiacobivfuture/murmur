//! The Tailscale network of this machine: installs the client, asks which
//! network to use, and logs in to it. Used by `murmur setup` and
//! `murmur doctor --fix`.

mod install;
mod server;

use std::time::Duration;

use murmur_tailnet::{Login, Progress, TAILSCALE_SERVER, TailnetError};
use server::Server;

use super::session::ask_number;
use crate::{CliError, Env, check::Os, interrupt::Interrupt, look::duration, text::clean};

/// Someone may have to ask an administrator meanwhile.
const LOGIN_LIMIT: Duration = Duration::from_secs(10 * 60);
const FLAG: &str = "--login-server <url>";

/// Whether the client is still finding out where it stands.
fn is_starting(state: &str) -> bool {
    matches!(state, "NoState" | "Starting")
}

/// Offers what is missing for a connected client, up to a login. `wanted` is
/// the address of a server given as an option, and `yes` stands for the answers
/// to simple confirmations. Returns whether anything was changed. What is still
/// missing then is for the checks to report.
pub async fn ready(env: &mut Env, wanted: Option<&str>, yes: bool) -> Result<bool, CliError> {
    // A wrong address is reported before anything is installed.
    let wanted = wanted.map(server::parse).transpose()?;
    let mut changed = false;
    if env.tailnet.status().await == Err(TailnetError::NotInstalled) {
        // Installing needs a person who has read what it does.
        if yes || !env.can_ask() || !install::offer(env).await? {
            return Ok(false);
        }
        changed = true;
    }
    match env.tailnet.status().await {
        Ok(_) => Ok(changed | known(env, wanted, yes, false).await?),
        Err(TailnetError::NotConnected(state)) if state == "Stopped" => {
            Ok(changed | known(env, wanted, yes, true).await?)
        }
        Err(TailnetError::NotConnected(state)) if state == "NeedsLogin" => {
            let server = match wanted {
                Some(server) => given(env, server)?,
                None if env.can_ask() => choose(env)?,
                None => return Ok(changed),
            };
            log_in(env, &server, false).await?;
            Ok(true)
        }
        _ => Ok(changed),
    }
}

/// The client is logged in to a network already.
async fn known(
    env: &mut Env,
    wanted: Option<Server>,
    yes: bool,
    stopped: bool,
) -> Result<bool, CliError> {
    let current = env.tailnet.control_url().await.ok();
    let server = match wanted {
        Some(server) if Some(&server.url) == current.as_ref() => None,
        Some(server) => {
            let server = given(env, server)?;
            if !yes {
                env.part("Another network", LEAVING);
                env.confirm(&format!("Leave this network for {}?", server.url), yes)?;
            }
            Some(server)
        }
        None if yes || !env.can_ask() => return Ok(false),
        None => {
            let place = describe(env, current.as_deref()).await;
            let (state, question) = if stopped {
                (
                    "logged in, but turned off",
                    "Turn it on and use this network?",
                )
            } else {
                ("connected", "Continue with this network?")
            };
            env.part(
                "Your network",
                &format!(
                    "Tailscale is {state}: {place}. murmur works between machines in the same \
                     network."
                ),
            );
            env.weigh(
                &["Nothing changes for other programs that use it."],
                &["Machines in another network cannot be reached from here."],
                "yes, if your other machines are in this network too. No lets you add another one.",
            );
            if env.agree(question, true, "--yes")? {
                None
            } else {
                env.note(LEAVING);
                Some(choose(env)?)
            }
        }
    };
    match server {
        Some(server) => log_in(env, &server, true).await.map(|()| true),
        None if stopped && env.can_ask() => turn_on(env).map(|()| true),
        None => Ok(false),
    }
}

const LEAVING: &str = "Tailscale uses one network at a time. Everything that goes through the \
                       current one stops: SSH, remote desktops, and murmur's connections to other \
                       machines. It stays saved, and `tailscale switch` goes back to it.";

async fn describe(env: &Env, server: Option<&str>) -> String {
    let server = match server {
        Some(TAILSCALE_SERVER) => "on Tailscale's own servers".into(),
        Some(server) => format!("on the private server {}", clean(server)),
        None => "on a server it does not name".into(),
    };
    match env.tailnet.tailnet().await {
        Ok(name) if !name.is_empty() => format!("{}, {server}", clean(&name)),
        _ => server,
    }
}

fn turn_on(env: &mut Env) -> Result<(), CliError> {
    let program = env.tailscale.clone();
    let failed = |detail: String| CliError::from(TailnetError::LoginFailed(detail));
    let ran = if needs_sudo(env) {
        env.system.attach("sudo", &[&program, "up"])
    } else {
        env.system.attach(&program, &["up"])
    };
    match ran {
        Ok(true) => Ok(()),
        Ok(false) => Err(failed("`tailscale up` did not succeed".into())),
        Err(error) => Err(failed(error.to_string())),
    }
}

fn choose(env: &mut Env) -> Result<Server, CliError> {
    env.part(
        "Which network?",
        "Every machine that should work with murmur must be in the same network. A server keeps \
         the list of machines; the traffic between them stays encrypted and does not pass \
         through it in readable form.",
    );
    env.option(
        1,
        "Tailscale's own servers",
        &[
            "Nothing to run yourself. You sign in with an account you have, such as Google, \
             Microsoft or GitHub.",
            "Free for personal use.",
        ],
        &["The company Tailscale knows your machines, their names and addresses."],
    );
    env.option(
        2,
        "A private server (Headscale)",
        &["The list of machines stays with you or your organization."],
        &["Someone must run that server and keep it up to date. You need its address."],
    );
    env.note(
        "Recommended: 1, unless you already have such a server or your other machines use one.",
    );
    if ask_number(env, "Which network?", 2, FLAG)? == 0 {
        return Ok(Server {
            url: TAILSCALE_SERVER.into(),
            encrypted: true,
        });
    }
    loop {
        let typed = env.ask_line(
            "Address of the server, such as https://headscale.example.com: ",
            "the address of the server",
            FLAG,
        )?;
        let server = match server::parse(&typed) {
            Ok(server) => server,
            Err(error) => {
                env.warn(&error.failure());
                continue;
            }
        };
        if !server.encrypted && !accept_plain(env)? {
            continue;
        }
        match server::reach(env, &server) {
            Ok(()) => return Ok(server),
            Err(error) => env.warn(&error.failure()),
        }
        if env.agree("Use this address anyway?", false, FLAG)? {
            return Ok(server);
        }
    }
}

/// Checks an address that was given as an option.
fn given(env: &mut Env, server: Server) -> Result<Server, CliError> {
    if !server.encrypted && !(env.can_ask() && accept_plain(env)?) {
        return Err(CliError::ServerAddress(
            "http is not encrypted, and only a person at a terminal can allow it",
        ));
    }
    if server.url != TAILSCALE_SERVER {
        server::reach(env, &server)?;
    }
    Ok(server)
}

fn accept_plain(env: &mut Env) -> Result<bool, CliError> {
    env.note("\nWarning: this address uses http, which is not encrypted.");
    env.weigh(
        &["It works with a server that has no certificate."],
        &[
            "Anyone between this machine and the server can read the login and pretend to be the \
             server. They could then add machines to your network.",
        ],
        "no. Give the server a certificate, and use https.",
    );
    env.agree("Use it without encryption?", false, FLAG)
}

fn needs_sudo(env: &mut Env) -> bool {
    matches!(env.host.os, Os::Linux(_)) && !install::is_root(env)
}

/// Logs in and waits. If the client was in a network before, a login that does
/// not finish brings that back.
async fn log_in(env: &mut Env, server: &Server, leaves: bool) -> Result<(), CliError> {
    if env.json {
        return Err(CliError::NeedsInput {
            what: "a person who opens the login page",
            flag: "it without --json",
        });
    }
    let sudo = needs_sudo(env);
    let client = if sudo {
        env.note(
            "\nTailscale needs administrator rights for this. sudo may ask for your password.",
        );
        env.tailnet.through(&env.sudo)
    } else {
        env.tailnet.clone()
    };
    let login = Login {
        server: server.url.clone(),
        operator: if sudo { operator(env, leaves)? } else { None },
        limit: LOGIN_LIMIT,
    };
    // Found out first: without it there would be no way back.
    let before = if leaves {
        let profiles = client.profiles().await?;
        profiles.into_iter().find(|p| p.selected).map(|p| p.id)
    } else {
        None
    };
    env.note(&format!("\nLogging in to {} ...", server.url));
    let interrupt = Interrupt::watch().map_err(|error| CliError::Input(error.to_string()))?;
    let result = tokio::select! {
        result = client.login(&login, |step| show(env, server, &step)) => result,
        () = interrupt.received() => Err(TailnetError::LoginCancelled),
    };
    let Err(error) = result else {
        env.note("This machine is in the network now.");
        return Ok(());
    };
    if let Some(id) = before {
        env.note("The login did not finish. Switching back to the network from before ...");
        match client.switch(&id).await {
            // It was off before, too.
            Ok(()) | Err(TailnetError::NotConnected(_)) => {}
            Err(problem) => {
                env.warn(&CliError::from(problem).failure());
                env.note(&format!(
                    "Run this yourself: tailscale switch {}",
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
                duration(LOGIN_LIMIT.as_secs())
            ));
        }
        Progress::Approve(url) => env.note(&format!(
            "\nAn administrator of the network must approve this machine:\n\n  {}\n",
            clean(url)
        )),
        Progress::Waiting(time) => env.note(&format!(
            "Still waiting ({} of {}).",
            duration(time.as_secs()),
            duration(LOGIN_LIMIT.as_secs())
        )),
    }
}

/// Asks who may control Tailscale without root in the new network.
fn operator(env: &mut Env, several: bool) -> Result<Option<String>, CliError> {
    let ran = env.system.run("id", &["-un"]);
    let name = ran.map_or(String::new(), |ran| ran.stdout.trim().to_owned());
    if name.is_empty() || !env.can_ask() {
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
