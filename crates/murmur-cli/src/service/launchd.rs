//! macOS: a LaunchAgent. A file in the LaunchAgents folder starts at login, so
//! a service without autostart is loaded from murmur's own folder instead.

use std::{fs, path::PathBuf, thread, time::Duration};

use super::{Action, Service, ServiceState, System, ask, install, must, remove, xml_escape};
use crate::CliError;

const LABEL: &str = "murmur.daemon";

/// launchd has no growing delay, so it waits a fixed ten seconds between starts.
pub fn launch_agent(program: &str, log: &str) -> String {
    agent(&xml_escape(program), &xml_escape(log))
}

fn agent(program: &str, log: &str) -> String {
    // launchd's own PATH leaves out Homebrew, which may provide `tailscale`.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key>
  <string>{LABEL}</string>
  <key>ProgramArguments</key>
  <array>
    <string>{program}</string>
    <string>daemon</string>
  </array>
  <key>RunAtLoad</key>
  <true/>
  <key>KeepAlive</key>
  <dict>
    <key>SuccessfulExit</key>
    <false/>
  </dict>
  <key>ThrottleInterval</key>
  <integer>10</integer>
  <key>EnvironmentVariables</key>
  <dict>
    <key>PATH</key>
    <string>/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin</string>
  </dict>
  <key>StandardErrorPath</key>
  <string>{log}</string>
</dict>
</plist>
"#
    )
}

/// Whether murmur wrote this, for whatever program and log.
fn is_ours(text: &str) -> bool {
    let after = |mark: &str| {
        let (_, rest) = text.split_once(mark)?;
        let (_, rest) = rest.split_once("<string>")?;
        rest.split_once("</string>").map(|(value, _)| value)
    };
    let found = after("<key>ProgramArguments</key>").zip(after("<key>StandardErrorPath</key>"));
    found.is_some_and(|(program, log)| agent(program, log) == text)
}

struct Paths {
    /// Starts at login.
    login: PathBuf,
    /// Starts only when asked.
    manual: PathBuf,
}

fn paths(service: &Service) -> Paths {
    let name = format!("{LABEL}.plist");
    Paths {
        login: service.folder.join(&name),
        manual: service.data.join(&name),
    }
}

fn contents(service: &Service) -> Result<String, CliError> {
    let log = service.data.join("daemon.log");
    Ok(launch_agent(service.program()?, &log.to_string_lossy()))
}

fn domain(system: &mut dyn System) -> Result<String, CliError> {
    let ran = ask(system, "id", &["-u"])?;
    let user = ran.stdout.trim();
    if user.is_empty() || !user.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(CliError::ServiceFailed("`id -u` gave no user ID".into()));
    }
    Ok(format!("gui/{user}"))
}

/// launchd refuses to load a service while the old one is still stopping.
fn bootstrap(system: &mut dyn System, domain: &str, path: &str) -> Result<(), CliError> {
    let mut result = Ok(());
    for _ in 0..5 {
        result = must(system, "launchctl", &["bootstrap", domain, path]);
        if result.is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(300));
    }
    result
}

pub(super) fn apply(
    service: &Service,
    action: Action,
    system: &mut dyn System,
) -> Result<(), CliError> {
    let paths = paths(service);
    let domain = domain(system)?;
    let target = format!("{domain}/{LABEL}");
    let loaded = ask(system, "launchctl", &["print", &target])?.success;
    let mut load = |path: &PathBuf, restart: bool| {
        let new = contents(service)?;
        let changed = fs::read_to_string(path).ok().as_ref() != Some(&new);
        // The log goes here, and launchd does not create folders.
        fs::create_dir_all(&service.data)
            .map_err(|error| CliError::ServiceFailed(error.to_string()))?;
        install(path, &new, is_ours)?;
        if loaded && restart && changed {
            // Only loading it again makes launchd read the new file.
            must(system, "launchctl", &["bootout", &target])?;
        } else if loaded {
            let kick = if restart { "-kp" } else { "-p" };
            return must(system, "launchctl", &["kickstart", kick, &target]);
        }
        bootstrap(system, &domain, &path.to_string_lossy())
    };
    let current = if paths.login.exists() {
        &paths.login
    } else {
        &paths.manual
    };
    match action {
        Action::Enable => load(&paths.login, false),
        Action::EnableLater => {
            // The log goes here, and launchd does not create folders.
            fs::create_dir_all(&service.data)
                .map_err(|error| CliError::ServiceFailed(error.to_string()))?;
            install(&paths.login, &contents(service)?, is_ours)
        }
        // A loaded service keeps running until logout.
        Action::Disable => remove(&paths.login),
        Action::Start => load(current, false),
        Action::Restart => load(current, true),
        Action::Stop if loaded => must(system, "launchctl", &["bootout", &target]),
        Action::Stop => Ok(()),
        Action::Remove => {
            if loaded {
                must(system, "launchctl", &["bootout", &target])?;
            }
            remove(&paths.login)?;
            remove(&paths.manual)
        }
    }
}

pub(super) fn state(service: &Service, system: &mut dyn System) -> Result<ServiceState, CliError> {
    let paths = paths(service);
    let target = format!("{}/{LABEL}", domain(system)?);
    let ran = ask(system, "launchctl", &["print", &target])?;
    let state = ran
        .stdout
        .lines()
        .find_map(|line| line.trim().strip_prefix("state = "))
        .unwrap_or("not loaded");
    let installed = fs::read_to_string(&paths.login).ok();
    let edited = installed.as_deref().is_some_and(|text| !is_ours(text));
    Ok(ServiceState {
        enabled: installed.is_some(),
        running: ran.success && state == "running",
        edited,
        outdated: match installed {
            Some(text) => !edited && text != contents(service)?,
            None => false,
        },
        detail: state.to_owned(),
    })
}
