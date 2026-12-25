//! Looks at the system without changing it.

use std::{
    fs,
    io::ErrorKind,
    net::{Ipv4Addr, UdpSocket},
    path::Path,
};

use murmur_tailnet::{Status, TailnetError};

use super::install::{Host, Os};
use crate::{Env, daemon::Daemon};

/// Shows and changes the firewall of macOS.
pub const FIREWALL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";

pub type Version = [u32; 3];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Port {
    Free,
    /// Used by the running murmur daemon.
    Murmur,
    Taken,
    Unusable(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Claude {
    Missing,
    Unreadable,
    Installed(Version),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Desktop {
    pub x11: bool,
    pub wayland: bool,
    pub i3_installed: bool,
    pub i3_running: bool,
    /// `None` if it could not be checked.
    pub notifications: Option<bool>,
}

/// The firewall of macOS, which decides for each program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Firewall {
    Allows,
    /// murmur is blocked, or not on its list. Then macOS asks on the screen,
    /// or blocks a background program without a word.
    MayBlock,
    /// It is set to block every program.
    BlocksAll,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub host: Host,
    pub tailnet: Result<Status, TailnetError>,
    /// `None` if Tailscale does not say.
    pub shields_up: Option<bool>,
    pub port_number: u16,
    pub port: Port,
    pub data: String,
    /// Free bytes, or why the folder cannot be written.
    pub space: Result<u64, String>,
    /// Why there is no service manager.
    pub service: Result<(), String>,
    pub claude: Claude,
    /// Only on Linux.
    pub desktop: Option<Desktop>,
    /// Only on macOS, and only if its own firewall is on.
    pub firewall: Option<Firewall>,
}

pub async fn gather(env: &mut Env) -> Facts {
    let tailnet = env.tailnet.status().await;
    let shields_up = match tailnet {
        Ok(_) => shields_up(env),
        Err(_) => None,
    };
    let port = match port(env.port) {
        Port::Taken if Daemon::connect(env).await.is_ok() => Port::Murmur,
        other => other,
    };
    let service = env
        .service
        .state(env.system.as_mut())
        .map(|_| ())
        .map_err(|error| error.failure().why);
    Facts {
        tailnet,
        shields_up,
        port_number: env.port,
        port,
        data: env.data.display().to_string(),
        space: space(&env.data),
        service,
        claude: claude(env),
        desktop: matches!(env.host.os, Os::Linux(_)).then(|| desktop(env)),
        firewall: matches!(env.host.os, Os::Mac { .. })
            .then(|| firewall(env))
            .flatten(),
        host: env.host.clone(),
    }
}

/// Apple does not promise the wording, so only what is certain counts.
fn firewall(env: &mut Env) -> Option<Firewall> {
    let program = env.service.program.to_string_lossy().into_owned();
    let mut ask = |args: &[&str]| {
        let ran = env.system.run(FIREWALL, args).ok()?;
        Some((ran.stdout + &ran.stderr).to_lowercase())
    };
    let state = ask(&["--getglobalstate"])?;
    if state.contains("state = 2") {
        return Some(Firewall::BlocksAll);
    }
    if !state.contains("state = 1") && !state.contains("enabled") {
        return None;
    }
    let listed = ask(&["--getappblocked", &program])?;
    Some(if listed.contains("permitted") {
        Firewall::Allows
    } else {
        Firewall::MayBlock
    })
}

pub fn shields_up(env: &mut Env) -> Option<bool> {
    let program = env.tailscale.clone();
    let ran = env.system.run(&program, &["debug", "prefs"]).ok()?;
    let prefs: serde_json::Value = serde_json::from_str(&ran.stdout).ok()?;
    prefs["ShieldsUp"].as_bool()
}

/// Binds the port for a moment, as the daemon would. Nothing is sent.
fn port(number: u16) -> Port {
    match UdpSocket::bind((Ipv4Addr::UNSPECIFIED, number)) {
        Ok(_) => Port::Free,
        Err(error) if error.kind() == ErrorKind::AddrInUse => Port::Taken,
        Err(error) => Port::Unusable(error.to_string()),
    }
}

/// Tests the folder, or the closest one above it that already exists, with a
/// file that is removed at once. Permission bits alone are not reliable.
fn space(folder: &Path) -> Result<u64, String> {
    let existing = folder
        .ancestors()
        .find(|folder| folder.exists())
        .ok_or("the folder has no existing parent")?;
    let probe = existing.join(format!(".murmur-check-{}", std::process::id()));
    let describe = |error: std::io::Error| format!("{}: {error}", existing.display());
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .map_err(describe)?;
    fs::remove_file(&probe).map_err(describe)?;
    fs4::available_space(existing).map_err(describe)
}

fn claude(env: &mut Env) -> Claude {
    // npm installs a script on Windows, which must be named in full.
    for program in ["claude", "claude.cmd"] {
        match env.system.run(program, &["--version"]) {
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Ok(ran) if ran.success => {
                return version(&ran.stdout).map_or(Claude::Unreadable, Claude::Installed);
            }
            _ => return Claude::Unreadable,
        }
        if env.host.os != Os::Windows {
            break;
        }
    }
    Claude::Missing
}

/// Reads "2.1.357 (Claude Code)".
fn version(text: &str) -> Option<Version> {
    let mut parts = text.split_whitespace().next()?.split('.').map(|part| {
        // A pre-release suffix does not matter here.
        let digits = part.split(|c: char| !c.is_ascii_digit()).next()?;
        digits.parse().ok()
    });
    Some([parts.next()??, parts.next()??, parts.next()??])
}

fn desktop(env: &mut Env) -> Desktop {
    let mut run = |program: &str, args: &[&str]| env.system.run(program, args).ok();
    // Lists services that would start on demand as well as running ones.
    let bus = run("busctl", &["--user", "--no-legend", "list"]).filter(|ran| ran.success);
    let notifications = bus.map(|ran| {
        ran.stdout
            .lines()
            .any(|line| line.split_whitespace().next() == Some("org.freedesktop.Notifications"))
    });
    Desktop {
        i3_installed: run("i3", &["--version"]).is_some(),
        i3_running: run("i3-msg", &["-t", "get_version"]).is_some_and(|ran| ran.success),
        x11: env.x11,
        wayland: env.wayland,
        notifications,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_versions_are_read() {
        assert_eq!(version("2.1.357 (Claude Code)\n"), Some([2, 1, 357]));
        assert_eq!(version("3.0.0-beta.1"), Some([3, 0, 0]));
        for bad in ["", "error", "2.1"] {
            assert_eq!(version(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_used_port_is_noticed() {
        let holder = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let number = holder.local_addr().unwrap().port();
        assert_eq!(port(number), Port::Taken);
        drop(holder);
        assert_eq!(port(number), Port::Free);
    }

    #[test]
    fn folders_that_do_not_exist_yet_are_tested_and_left_alone() {
        let temp = tempfile::tempdir().unwrap();
        assert!(space(&temp.path().join("a/b")).unwrap() > 0);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
        let file = temp.path().join("file");
        fs::write(&file, "").unwrap();
        assert!(space(&file).is_err());
    }
}
