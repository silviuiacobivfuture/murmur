//! Decides what the facts mean, and what to do about them.

use murmur_core::Diagnostic;
use murmur_tailnet::TailnetError;

use super::{
    Check, Repair,
    facts::{Claude, Desktop, Facts, Firewall, Port, Version},
    install::Tool,
};
use crate::text::bytes;

/// The first version that tells murmur when a Claude session is renamed.
const CLAUDE_NEEDED: Version = [2, 1, 348];
const SPACE_NEEDED: u64 = 500_000_000;

pub fn judge(facts: &Facts) -> Vec<Check> {
    let mut checks = vec![system(facts)];
    tailnet(facts, &mut checks);
    checks.extend(facts.firewall.map(firewall));
    checks.extend([port(facts), storage(facts), service(facts), claude(facts)]);
    if let Some(desktop) = facts.desktop {
        desktop_checks(facts, desktop, &mut checks);
    }
    checks
}

fn system(facts: &Facts) -> Check {
    let name = &facts.host.name;
    if facts.host.supported {
        Check::ok("System", true, name)
    } else {
        Check::bad(
            "System",
            "system.unsupported",
            format!("murmur does not support {name}"),
            "use Linux, macOS or Windows on a 64-bit Intel, AMD or ARM processor",
        )
    }
}

fn tailnet(facts: &Facts, checks: &mut Vec<Check>) {
    const NAME: &str = "Tailscale";
    let host = &facts.host;
    let status = match &facts.tailnet {
        Ok(status) => status,
        Err(error) => {
            let fix = match error {
                TailnetError::NotInstalled => host.install(Tool::Tailscale),
                TailnetError::ServiceDown(_) | TailnetError::TimedOut => {
                    host.start_tailscale().into()
                }
                TailnetError::NotConnected(state) if state == "NeedsMachineAuth" => {
                    "ask the network's administrator to approve this machine".into()
                }
                TailnetError::NotConnected(state) if state == "Stopped" => {
                    host.turn_on_tailscale().into()
                }
                TailnetError::NotConnected(_) => host.connect_tailscale().into(),
                _ => error.fix(),
            };
            let found = format!("{error}: {}", error.why());
            let check = Check::bad(NAME, error.code(), found, fix);
            // An approval must come from the network's administrator.
            let can_repair = match error {
                TailnetError::NotInstalled => host.can_install_tailscale(),
                TailnetError::ServiceDown(_) | TailnetError::TimedOut => {
                    host.start_step(false).is_some()
                }
                TailnetError::NotConnected(state) => state != "NeedsMachineAuth",
                _ => false,
            };
            checks.push(match can_repair {
                true => check.repaired_by(Repair::Tailscale),
                false => check,
            });
            return;
        }
    };
    let address = status.this.addresses.first();
    let address = address.map_or(String::new(), |address| format!(" ({address})"));
    let found = format!("connected as {}{address}", status.this.hostname);
    checks.push(Check::ok(NAME, true, found));
    checks.push(match facts.shields_up {
        Some(false) => Check::ok("Incoming", true, "other machines can connect"),
        Some(true) => Check::bad(
            "Incoming",
            "tailnet.shields_up",
            "Tailscale blocks all incoming connections",
            host.allow_incoming(),
        )
        .repaired_by(Repair::AllowIncoming),
        None => Check::warning(
            "Incoming",
            "tailnet.shields_unknown",
            "Tailscale does not say whether it blocks incoming connections",
            "if it does, other machines cannot reach this one",
            host.allow_incoming(),
        ),
    });
}

fn firewall(firewall: Firewall) -> Check {
    const LOST: &str = "other machines may not find this one or reach it";
    const NAME: &str = "Firewall";
    match firewall {
        Firewall::Allows => Check::ok(NAME, false, "it lets murmur through"),
        Firewall::MayBlock => Check::warning(
            NAME,
            "system.firewall",
            "this Mac's firewall is on and does not list murmur as allowed",
            LOST,
            "murmur doctor --fix",
        )
        .repaired_by(Repair::Firewall),
        Firewall::BlocksAll => Check::warning(
            NAME,
            "system.firewall",
            "this Mac's firewall blocks all incoming connections",
            LOST,
            "in System Settings, Network, Firewall, Options, turn off \"Block all incoming \
             connections\"",
        ),
    }
}

fn port(facts: &Facts) -> Check {
    let number = facts.port_number;
    match &facts.port {
        Port::Free => Check::ok("Port", true, format!("UDP {number} is free")),
        Port::Murmur => Check::ok("Port", true, format!("UDP {number} is used by murmur")),
        Port::Taken => Check::bad(
            "Port",
            "system.port_taken",
            format!("another program uses UDP port {number}"),
            format!(
                "find it, then stop it: {}",
                facts.host.find_port_user(number)
            ),
        ),
        Port::Unusable(why) => Check::bad(
            "Port",
            "system.port_blocked",
            format!("UDP port {number} cannot be used: {why}"),
            "allow murmur in this system's security settings",
        ),
    }
}

fn storage(facts: &Facts) -> Check {
    let folder = &facts.data;
    match &facts.space {
        Err(why) => Check::bad(
            "Storage",
            "system.folder_blocked",
            format!("murmur cannot write to {folder}: {why}"),
            "make yourself the owner of that folder and allow writing",
        ),
        Ok(free) if *free < SPACE_NEEDED => Check::bad(
            "Storage",
            "system.low_space",
            format!("only {} free for {folder}", bytes(*free)),
            format!("free at least {} on that disk", bytes(SPACE_NEEDED)),
        ),
        Ok(free) => Check::ok(
            "Storage",
            true,
            format!("{} free for {folder}", bytes(*free)),
        ),
    }
}

fn service(facts: &Facts) -> Check {
    match &facts.service {
        Ok(()) => Check::ok("Background", false, "murmur can run as a service"),
        Err(why) => Check::warning(
            "Background",
            "service.unsupported",
            why,
            "murmur does not start by itself or restart after a failure",
            "start `murmur daemon` from your own startup script",
        ),
    }
}

fn claude(facts: &Facts) -> Check {
    const NAME: &str = "Claude Code";
    let text = |version: Version| version.map(|part| part.to_string()).join(".");
    if !facts.has_plugin && facts.claude != Claude::Missing {
        return Check::warning(
            NAME,
            "claude.no_plugin",
            "murmur is not added to Claude Code yet",
            "this machine has no agents, since Claude does not know /murmur",
            "murmur plugin install",
        )
        .repaired_by(Repair::Plugin);
    }
    match facts.claude {
        Claude::Installed(version) if version >= CLAUDE_NEEDED => {
            Check::ok(NAME, false, format!("version {}", text(version)))
        }
        Claude::Installed(version) => Check::warning(
            NAME,
            "claude.outdated",
            format!(
                "version {} is older than {}",
                text(version),
                text(CLAUDE_NEEDED)
            ),
            "agents keep their old name when you rename a Claude session",
            "claude update",
        ),
        Claude::Unreadable => Check::warning(
            NAME,
            "claude.unreadable",
            "`claude --version` did not print a version",
            "agents on this machine may not work",
            "claude doctor",
        ),
        Claude::Missing => Check::warning(
            NAME,
            "claude.missing",
            "the `claude` command was not found",
            "this machine can have no agents; clips, files and messages to others work",
            facts.host.install(Tool::Claude),
        ),
    }
}

fn desktop_checks(facts: &Facts, desktop: Desktop, checks: &mut Vec<Check>) {
    if !desktop.x11 && !desktop.wayland {
        checks.push(Check::warning(
            "Desktop",
            "desktop.no_display",
            "there is no graphical session",
            "murmur's window, the clipboard, hotkeys and notifications",
            "nothing to do on a server; otherwise run this from the desktop",
        ));
        return;
    }
    checks.push(Check::ok("Desktop", false, "a display is available"));
    let lost = "alerts for approvals; `murmur status` still lists them";
    let install = facts.host.install(Tool::Notifications);
    checks.push(match desktop.notifications {
        Some(true) => Check::ok(
            "Notifications",
            false,
            "a notification service is available",
        ),
        Some(false) => Check::warning(
            "Notifications",
            "notify.unavailable",
            "no notification service is installed",
            lost,
            install,
        ),
        None => Check::warning(
            "Notifications",
            "notify.unknown",
            "the notification service could not be checked",
            lost,
            format!("if you see no alerts: {install}"),
        ),
    });
}
