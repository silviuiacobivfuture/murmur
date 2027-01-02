//! Installs the Tailscale client, after the Human said yes.

use std::time::Duration;

use murmur_tailnet::TailnetError;
use tokio::time::{Instant, sleep};

use crate::{
    CliError, Env,
    check::{Fetcher, Means, Os, Step},
};

/// Returns whether the client is installed now.
pub async fn offer(env: &mut Env) -> Result<bool, CliError> {
    let failed = |detail: String| CliError::InstallFailed(detail);
    let folder = tempfile::tempdir().map_err(|error| failed(error.to_string()))?;
    let root = is_root(env);
    let means = Means {
        fetcher: fetcher(env),
        winget: works(env, "winget"),
        root,
        folder: &folder.path().to_string_lossy(),
    };
    let Some(plan) = env.host.plan(means) else {
        if env.host.can_install_tailscale() {
            env.note("murmur cannot install it here: curl or wget is needed to download it.");
        }
        return Ok(false);
    };
    let linux = matches!(env.host.os, Os::Linux(_));
    let service = env.host.start_step(root).filter(|_| linux);

    env.part(
        "Install Tailscale",
        "murmur can install the latest version for you. It would run exactly this:",
    );
    for step in &plan.0 {
        env.note(&format!("  {}", step.shown()));
    }
    if let Some(service) = &service {
        env.note(&format!(
            "  {}   (if its service does not run by then)",
            service.shown()
        ));
    }
    env.note(
        "This changes the whole system and needs administrator rights. Your system may ask for \
         your password; murmur does not see it.",
    );
    env.weigh(
        &["You need no other instructions, and it comes from the official source."],
        &["One more system service runs all the time, with administrator rights."],
        "yes, unless somebody else manages the programs on this machine.",
    );
    if !env.agree("Install Tailscale now?", false, "a terminal")? {
        env.note("Nothing was installed.");
        return Ok(false);
    }

    let result = plan.0.iter().try_for_each(|step| run(env, step));
    env.tailscale = env.tailnet.program_name();
    let status = env.tailnet.status().await;
    if status == Err(TailnetError::NotInstalled) {
        result.map_err(failed)?;
        return Err(failed(
            "the installation ended, but there is still no `tailscale` command".into(),
        ));
    }
    // Some installers report a failure although the client is there, for
    // example when a restart is due.
    if let Err(problem) = result {
        env.warn(&failed(problem).failure());
    }
    if let (Some(service), Err(TailnetError::ServiceDown(_))) = (&service, status) {
        run(env, service).map_err(failed)?;
    }
    if matches!(env.host.os, Os::Mac { .. }) {
        env.ask_line(
            "\nThe Tailscale app is opening. Allow its system extension and its VPN \
             configuration when macOS asks. You do not need to sign in there. Then press Enter \
             here. ",
            "your confirmation",
            "a terminal",
        )?;
    }
    settle(env).await;
    env.note("Tailscale is installed.");
    Ok(true)
}

/// Fails with what went wrong.
pub fn run(env: &mut Env, step: &Step) -> Result<(), String> {
    let args: Vec<_> = step.args.iter().map(String::as_str).collect();
    env.note(&format!("\n> {}", step.shown()));
    let done = match step.must_say {
        None => env.system.attach(step.program, &args),
        Some(words) => {
            let ran = env.system.run(step.program, &args);
            ran.map(|ran| ran.success && ran.stdout.contains(words))
        }
    };
    let problem = match done {
        Ok(true) => return Ok(()),
        Ok(false) if step.must_say.is_some() => "the download is not signed by Tailscale".into(),
        Ok(false) => format!("`{}` did not succeed", step.shown()),
        Err(error) => format!("`{}` did not start: {error}", step.program),
    };
    Err(problem)
}

/// Gives Tailscale a moment to answer and to reach its net, after something changed.
pub async fn settle(env: &Env) {
    let deadline = Instant::now() + env.start_timeout;
    while Instant::now() < deadline {
        match env.tailnet.status().await {
            Err(TailnetError::ServiceDown(_) | TailnetError::TimedOut) => {}
            Err(TailnetError::NotConnected(state))
                if matches!(state.as_str(), "NoState" | "Starting") => {}
            Ok(status) if !status.this.online => {}
            _ => return,
        }
        sleep(Duration::from_millis(200)).await;
    }
}

pub fn fetcher(env: &mut Env) -> Option<Fetcher> {
    if works(env, "curl") {
        Some(Fetcher::Curl)
    } else if works(env, "wget") {
        Some(Fetcher::Wget)
    } else {
        None
    }
}

fn works(env: &mut Env, program: &str) -> bool {
    let ran = env.system.run(program, &["--version"]);
    ran.is_ok_and(|ran| ran.success)
}

pub fn is_root(env: &mut Env) -> bool {
    let ran = env.system.run("id", &["-u"]);
    env.host.os != Os::Windows && ran.is_ok_and(|ran| ran.stdout.trim() == "0")
}
