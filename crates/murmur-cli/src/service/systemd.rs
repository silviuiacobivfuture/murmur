//! Linux: a systemd user unit.

use std::{fs, path::PathBuf};

use super::{Action, Service, ServiceState, System, ask, holders, install, must, remove};
use crate::CliError;

const UNIT: &str = "murmur.service";

/// `program` must not contain control characters.
pub fn systemd_unit(program: &str) -> String {
    let program = program
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('%', "%%");
    // Older systemd versions ignore the two backoff settings.
    format!(
        "[Unit]
Description=murmur: messages, files and clipboard between your machines
StartLimitIntervalSec=0

[Service]
ExecStart=\"{program}\" daemon
Restart=on-failure
RestartSec=1
RestartSteps=6
RestartMaxDelaySec=60
# Otherwise the C library keeps freed memory apart for each thread.
Environment=MALLOC_ARENA_MAX=1

[Install]
WantedBy=default.target
"
    )
}

/// Whether murmur wrote this, for whatever program. The Human may have changed any line.
fn is_ours(text: &str) -> bool {
    let start = |line: &&str| line.starts_with("ExecStart=\"") && line.ends_with("\" daemon");
    let usual = systemd_unit("");
    let Some(line) = text.lines().find(start) else {
        return false;
    };
    usual.replace("ExecStart=\"\" daemon", line) == text
}

fn path(service: &Service) -> PathBuf {
    service.folder.join(UNIT)
}

pub(super) fn apply(
    service: &Service,
    action: Action,
    system: &mut dyn System,
) -> Result<(), CliError> {
    if action == Action::Restart {
        // systemd ends all that the service started, and the clipboard with it.
        holders::take_out(system);
    }
    let mut systemctl = |args: &[&str]| {
        let all: Vec<_> = ["--user"].iter().chain(args).copied().collect();
        must(system, "systemctl", &all)
    };
    let install = |systemctl: &mut dyn FnMut(&[&str]) -> Result<(), CliError>| {
        install(&path(service), &systemd_unit(service.program()?), is_ours)?;
        systemctl(&["daemon-reload"])
    };
    match action {
        Action::Enable => {
            install(&mut systemctl)?;
            systemctl(&["enable", "--now", UNIT])
        }
        Action::EnableLater => {
            install(&mut systemctl)?;
            systemctl(&["enable", UNIT])
        }
        // The unit stays, so that `murmur service start` still works.
        Action::Disable if path(service).exists() => systemctl(&["disable", UNIT]),
        Action::Disable => Ok(()),
        Action::Start => {
            install(&mut systemctl)?;
            systemctl(&["start", UNIT])
        }
        Action::Stop if path(service).exists() => systemctl(&["stop", UNIT]),
        Action::Stop => Ok(()),
        Action::Remove if path(service).exists() => {
            systemctl(&["disable", "--now", UNIT])?;
            remove(&path(service))?;
            systemctl(&["daemon-reload"])
        }
        Action::Remove => Ok(()),
        Action::Restart => {
            install(&mut systemctl)?;
            systemctl(&["restart", UNIT])
        }
    }
}

pub(super) fn state(service: &Service, system: &mut dyn System) -> Result<ServiceState, CliError> {
    let properties = "--property=ActiveState,SubState,UnitFileState,NRestarts";
    let ran = ask(system, "systemctl", &["--user", "show", UNIT, properties])?;
    if !ran.success {
        return Err(CliError::ServiceUnsupported(format!(
            "systemctl: {}",
            ran.stderr.trim()
        )));
    }
    let value = |name: &str| {
        ran.stdout
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
            .unwrap_or_default()
    };
    let installed = fs::read_to_string(path(service)).ok();
    let restarts = value("NRestarts");
    let mut detail = format!("{} ({})", value("ActiveState"), value("SubState"));
    if !matches!(restarts, "" | "0") {
        detail += &format!(", restarted after a failure: {restarts}");
    }
    let edited = installed.as_deref().is_some_and(|text| !is_ours(text));
    Ok(ServiceState {
        enabled: value("UnitFileState") == "enabled",
        running: value("ActiveState") == "active",
        edited,
        outdated: match installed {
            Some(text) => !edited && text != systemd_unit(service.program()?),
            None => false,
        },
        detail,
    })
}
