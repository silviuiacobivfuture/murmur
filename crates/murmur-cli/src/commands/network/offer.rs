//! What murmur can do itself in each state of the net, and the choice of the net. Each
//! part shows its commands and asks first. `false` leaves it to the person.

use murmur_proto::SetupState;
use murmur_tailnet::{TAILSCALE_SERVER, TailnetError};

use super::{
    install, login,
    server::{self, Server},
};
use crate::{CliError, Env, commands::setup_log::met, prompt::Offer};

const FLAG: &str = "--login-server <url>";

/// `chosen` keeps the server, for the command that the person gets after a no.
pub async fn offer(
    env: &mut Env,
    state: SetupState,
    wanted: Option<&Server>,
    chosen: &mut Option<Server>,
) -> Result<bool, CliError> {
    match state {
        SetupState::NoTailscale => {
            let result = install::offer(env).await;
            if matches!(result, Err(CliError::InstallFailed(_))) {
                met(env, SetupState::InstallFailed);
            }
            result
        }
        SetupState::TailscaleDown => start(env).await,
        SetupState::TailscaleOff => turn_on(env).await,
        SetupState::SignedOut | SetupState::OtherNet => {
            let server = match wanted {
                Some(server) if is_usable(env, server)? => server.clone(),
                Some(_) => return Ok(false),
                None => choose(env)?,
            };
            *chosen = Some(server.clone());
            let result = login::offer(env, &server, state == SetupState::OtherNet).await;
            if matches!(result, Err(CliError::Tailnet(_))) {
                met(env, SetupState::SignInFailed);
            }
            result
        }
        _ => Ok(false),
    }
}

async fn start(env: &mut Env) -> Result<bool, CliError> {
    // It runs, and only needs a moment.
    if let Err(TailnetError::NotConnected(_)) = env.tailnet.status().await {
        install::settle(env).await;
        return Ok(true);
    }
    let root = install::is_root(env);
    let Some(step) = env.host.start_step(root) else {
        return Ok(false);
    };
    login::would_run(env, &step.shown());
    if !env.agree("Start Tailscale now?", false, "a terminal")? {
        return Ok(false);
    }
    if let Err(problem) = install::run(env, &step) {
        env.note(&format!("That did not work: {problem}."));
        return Ok(false);
    }
    install::settle(env).await;
    Ok(true)
}

async fn turn_on(env: &mut Env) -> Result<bool, CliError> {
    let program = env.tailscale.clone();
    let line = match login::needs_sudo(env) {
        true => vec!["sudo", &program, "up"],
        false => vec![&program, "up"],
    };
    let shown = line.join(" ");
    login::would_run(env, &shown);
    if !env.agree("Turn Tailscale on now?", false, "a terminal")? {
        return Ok(false);
    }
    let problem = match env.system.attach(line[0], &line[1..]) {
        Ok(true) => {
            install::settle(env).await;
            return Ok(true);
        }
        Ok(false) => format!("`{shown}` did not succeed"),
        Err(error) => format!("`{shown}` did not start: {error}"),
    };
    env.note(&format!("That did not work: {problem}."));
    Ok(false)
}

fn choose(env: &mut Env) -> Result<Server, CliError> {
    env.part(
        "Which network?",
        "Every machine that should work with murmur must be in the same network. A server keeps \
         the list of machines; the traffic between them stays encrypted and does not pass \
         through it in readable form.",
    );
    let offers = [
        Offer::new(
            "Tailscale's own servers",
            "Nothing to run yourself, and free for personal use. You sign in with an account you \
             have, such as Google, Microsoft or GitHub. The company Tailscale then knows your \
             machines, their names and addresses.",
        ),
        Offer::new(
            "A private server (Headscale)",
            "The list of machines stays with you or your organization. Somebody must run that \
             server and update it. You need its address.",
        ),
    ];
    env.note(
        "Recommended: 1, unless you already have such a server or your other machines use one.",
    );
    if env.choose("Which network?", &offers, FLAG)? == 0 {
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
        match server::parse(&typed) {
            Ok(server) if is_usable(env, &server)? => return Ok(server),
            Ok(_) => {}
            Err(error) => env.warn(&error.failure()),
        }
    }
}

/// Checks the server before the login, which first leaves the net of now.
fn is_usable(env: &mut Env, server: &Server) -> Result<bool, CliError> {
    if server.url == TAILSCALE_SERVER {
        return Ok(true);
    }
    if !server.encrypted && !accept_plain(env)? {
        return Ok(false);
    }
    match server::reach(env, server) {
        Ok(()) => Ok(true),
        Err(error) => {
            env.warn(&error.failure());
            env.agree("Use this address anyway?", false, FLAG)
        }
    }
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
