//! Runs the `ssh` program of the system, so that nobody ever sees a question about a
//! host key.

use std::{
    net::IpAddr,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use murmur_core::Label;
use murmur_proto::{SshInfo, SshProblem};
use tokio::{process::Command, time::timeout};

/// For a login that works, on a slow network.
const PROBE: Duration = Duration::from_secs(12);
/// What `ssh` ends with if there was no connection.
pub const NO_CONNECTION: i32 = 255;

pub struct Target {
    pub machine: Label,
    pub address: IpAddr,
    pub port: u16,
    pub user: String,
}

impl Target {
    pub fn of(info: &SshInfo) -> Option<Self> {
        Some(Self {
            machine: info.machine.clone(),
            address: info.address?,
            port: info.port,
            user: info.user.clone(),
        })
    }

    fn command(&self) -> Command {
        let mut ssh = Command::new(program());
        let address = format!("HostName={}", self.address);
        ssh.args(["-o", &address, "-o", &format!("Port={}", self.port)]);
        ssh.args(["-o", &format!("User={}", self.user)]);
        ssh
    }

    /// The Human's own setup. With `known`, the server must have one of those keys.
    /// Without it, their own list of known machines decides.
    fn own(&self, known: Option<&Known>) -> Command {
        let mut ssh = self.command();
        match known {
            Some(known) => known.require(&mut ssh),
            None => _ = ssh.args(["-o", "StrictHostKeyChecking=yes"]),
        }
        ssh
    }

    /// Nothing but the key at `agent`. None of the Human's settings count.
    pub fn fresh(&self, known: &Known, agent: &Path) -> Command {
        let mut ssh = self.command();
        known.require(&mut ssh);
        ssh.args(["-F", "none", "-o", "BatchMode=yes"])
            .args([
                "-o",
                "IdentityFile=none",
                "-o",
                "IdentityAgent=SSH_AUTH_SOCK",
            ])
            .args(["-o", "PreferredAuthentications=publickey"])
            .args(["-o", "ForwardAgent=no", "-o", "ConnectTimeout=15"])
            .args(["-o", "ServerAliveInterval=30"])
            .env("SSH_AUTH_SOCK", agent);
        ssh
    }

    /// Finds a way in that the Human set up themselves. Asks nothing.
    pub async fn find_own(&self, known: Option<&Known>) -> Result<Option<Command>, SshProblem> {
        // Their own list also knows servers that murmur cannot see, such as the one
        // of Tailscale. It is asked only then: servers count each login that fails.
        for known in known.map(Some).into_iter().chain([None]) {
            let mut probe = self.own(known);
            probe
                .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=5", "-T"])
                .args(["-o", "ControlMaster=no", "-o", "ClearAllForwardings=yes"])
                .args(["--", self.machine.as_str(), "exit 0"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .kill_on_drop(true);
            match timeout(PROBE, probe.output()).await {
                Ok(Ok(done)) if done.status.success() => return Ok(Some(self.own(known))),
                Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                    return Err(SshProblem::NoClient);
                }
                Ok(Ok(done)) if is_other_server(&done.stderr) => {}
                _ => break,
            }
        }
        Ok(None)
    }
}

/// `ssh` itself has no other languages.
fn is_other_server(said: &[u8]) -> bool {
    String::from_utf8_lossy(said).contains("Host key verification failed")
}

/// Runs it in this terminal, and returns what it ended with.
pub async fn run(
    mut ssh: Command,
    machine: &Label,
    command: &[String],
    has_terminal: bool,
) -> Result<i32, SshProblem> {
    if has_terminal {
        ssh.arg("-t");
    }
    ssh.args(["--", machine.as_str()]).args(command);
    match ssh.status().await {
        Ok(status) => Ok(status.code().unwrap_or(NO_CONNECTION)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err(SshProblem::NoClient),
        Err(error) => Err(SshProblem::Failed(error.to_string())),
    }
}

fn program() -> PathBuf {
    // It is there even where it is not in the PATH.
    let system = std::env::var_os("SystemRoot").filter(|_| cfg!(windows));
    let own = system.map(|system| PathBuf::from(system).join("System32/OpenSSH/ssh.exe"));
    own.filter(|own| own.exists())
        .unwrap_or_else(|| "ssh".into())
}

/// A file with the host keys that the machine itself named.
pub struct Known {
    file: PathBuf,
    alias: String,
}

impl Known {
    /// `None` if the machine named none.
    pub fn write(folder: &Path, machine: &Label, keys: &[String]) -> std::io::Result<Option<Self>> {
        if keys.is_empty() {
            return Ok(None);
        }
        let alias = format!("murmur-{machine}");
        let file = folder.join("known_hosts");
        let line = |key: &String| format!("{alias} {}\n", key.replace(['\r', '\n'], " "));
        std::fs::write(&file, keys.iter().map(line).collect::<String>())?;
        Ok(Some(Self { file, alias }))
    }

    fn require(&self, ssh: &mut Command) {
        // Windows takes these too, and a backslash would begin something else.
        let file = self.file.to_string_lossy().replace('\\', "/");
        ssh.args(["-o", "StrictHostKeyChecking=yes", "-o", "UpdateHostKeys=no"])
            .args([
                "-o",
                "GlobalKnownHostsFile=/dev/null",
                "-o",
                "CheckHostIP=no",
            ])
            .args(["-o", &format!("UserKnownHostsFile=\"{file}\"")])
            .args(["-o", &format!("HostKeyAlias={}", self.alias)]);
    }
}
