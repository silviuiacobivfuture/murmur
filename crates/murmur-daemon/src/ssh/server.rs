//! What the SSH server of this machine is like. murmur only looks, and never turns it
//! on or changes its settings.

use std::{
    fs,
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use murmur_proto::SshProblem;
use tokio::{process::Command, time::timeout};

use super::authorized;
use crate::hub::lock;

const PATIENCE: Duration = Duration::from_secs(3);
const PORT: u16 = 22;
/// New servers refuse an address for a while that often connects without a login.
const FRESH: Duration = Duration::from_secs(20);

/// Where to look.
#[derive(Debug, Clone)]
pub(super) struct Place {
    pub(super) home: PathBuf,
    /// The folder with the settings of the server. `None` in tests.
    pub(super) settings: Option<PathBuf>,
    pub(super) seen: Arc<Mutex<Option<Seen>>>,
}

/// What a server said of itself.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    at: Instant,
    port: u16,
    name: String,
    host_keys: Vec<String>,
}

impl Place {
    pub(super) fn real() -> Option<Self> {
        let settings = match std::env::var_os("ProgramData") {
            Some(data) if cfg!(windows) => PathBuf::from(data).join("ssh"),
            _ => "/etc/ssh".into(),
        };
        Some(Self {
            home: std::env::home_dir()?,
            settings: Some(settings),
            seen: Arc::default(),
        })
    }
}

/// How the server is now.
#[derive(Debug, Clone)]
pub(super) struct Server {
    pub(super) port: u16,
    /// Such as `OpenSSH_10.0`. `None` if none answers.
    pub(super) name: Option<String>,
    pub(super) host_keys: Vec<String>,
    pub(super) problem: Option<SshProblem>,
}

/// `port` is what the Human chose for this machine.
pub(super) async fn look(place: &Place, port: Option<u16>, user: &str) -> Server {
    let settings = place.settings.as_deref().map(Settings::read);
    let settings = settings.unwrap_or_default();
    let port = port.or(settings.port).unwrap_or(PORT);
    let Some(seen) = meet(place, port).await else {
        let system = std::env::consts::OS.into();
        return Server {
            port,
            name: None,
            host_keys: Vec::new(),
            problem: Some(SshProblem::NoServer { system, port }),
        };
    };
    let problem = match problem(place, &settings, user).await {
        None if seen.host_keys.is_empty() => Some(SshProblem::NoHostKey),
        problem => problem,
    };
    Server {
        port,
        name: Some(seen.name),
        host_keys: seen.host_keys,
        problem,
    }
}

/// Connects to the server, unless it just did.
async fn meet(place: &Place, port: u16) -> Option<Seen> {
    let known = lock(&place.seen).clone();
    let is_fresh = |seen: &Seen| seen.port == port && seen.at.elapsed() < FRESH;
    if let Some(known) = known.filter(is_fresh) {
        return Some(known);
    }
    let greeted = tokio::task::spawn_blocking(move || greet(port)).await;
    let (address, name) = greeted.ok().flatten()?;
    let seen = Seen {
        at: Instant::now(),
        port,
        name,
        host_keys: host_keys(place, address, port).await,
    };
    // One without keys may only be starting.
    if !seen.host_keys.is_empty() {
        *lock(&place.seen) = Some(seen.clone());
    }
    Some(seen)
}

/// What the server calls itself, and where it answers.
fn greet(port: u16) -> Option<(IpAddr, String)> {
    let own: [IpAddr; 2] = [Ipv4Addr::LOCALHOST.into(), Ipv6Addr::LOCALHOST.into()];
    own.into_iter().find_map(|address| {
        let there = SocketAddr::new(address, port);
        let mut stream = TcpStream::connect_timeout(&there, PATIENCE).ok()?;
        stream.set_read_timeout(Some(PATIENCE)).ok()?;
        // Otherwise the server notes a client that said nothing.
        let _ = stream.write_all(b"SSH-2.0-murmur\r\n");
        let mut said = Vec::new();
        let mut byte = [0];
        while said.len() < 255 && stream.read(&mut byte).ok()? == 1 && byte != *b"\n" {
            said.extend(byte);
        }
        let said = String::from_utf8(said).ok()?;
        let name = said.trim_end().strip_prefix("SSH-2.0-")?;
        let name = name.chars().filter(|c| c.is_ascii_graphic() || *c == ' ');
        Some((address, name.collect()))
    })
}

/// How others recognise this server. It is asked itself, since only it knows which
/// keys it uses.
async fn host_keys(place: &Place, address: IpAddr, port: u16) -> Vec<String> {
    let mut scan = quiet("ssh-keyscan");
    scan.args(["-T", "3", "-t", "ed25519,ecdsa,rsa", "-p"])
        .args([port.to_string(), address.to_string()]);
    let said = run(scan).await.map_or_else(String::new, |(said, _)| said);
    let lines = said.lines().filter(|line| !line.starts_with('#'));
    let mut keys: Vec<_> = lines
        .filter_map(|line| line.split_once(' '))
        .filter_map(|(_, key)| host_key(key))
        .collect();
    if let (true, Some(settings)) = (keys.is_empty(), &place.settings) {
        let names = ["ed25519", "ecdsa", "rsa"].map(|kind| format!("ssh_host_{kind}_key.pub"));
        let read = names
            .iter()
            .map(|name| fs::read_to_string(settings.join(name)));
        keys = read.flatten().filter_map(|key| host_key(&key)).collect();
    }
    keys
}

/// Without a comment, and only if it can stand in a file of known hosts.
fn host_key(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let (kind, key) = (words.next()?, words.next()?);
    let is_kind = kind == "ssh-ed25519" || kind == "ssh-rsa" || kind.starts_with("ecdsa-sha2-");
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "+/=-".contains(c);
    (is_kind && format!("{kind}{key}").chars().all(is_plain)).then(|| format!("{kind} {key}"))
}

/// Why a key of murmur would not let anybody in here.
async fn problem(place: &Place, settings: &Settings, user: &str) -> Option<SshProblem> {
    if settings.keys_off {
        return Some(SshProblem::KeysOff);
    }
    let files = settings.keys_file.as_deref();
    if let Some(files) = files.filter(|files| !reads_ours(files, user)) {
        return Some(SshProblem::KeysElsewhere(files.into()));
    }
    // The tests are on a home folder of their own.
    if place.settings.is_some() {
        if cfg!(windows) && is_administrator().await {
            return Some(SshProblem::Administrator);
        }
        if cfg!(target_os = "macos") && !may_log_in(user).await {
            return Some(SshProblem::NotInGroup(user.into()));
        }
    }
    authorized::check(&place.home).err()
}

fn reads_ours(files: &str, user: &str) -> bool {
    files.split_whitespace().any(|file| {
        let file = file.trim_matches('"').replace("%u", user);
        file.trim_start_matches("%h/") == ".ssh/authorized_keys"
            || (file.starts_with('/') && file.ends_with(&format!("/{user}/.ssh/authorized_keys")))
    })
}

/// Windows then reads the keys from one file for all administrators.
async fn is_administrator() -> bool {
    let mut ask = quiet("whoami");
    ask.args(["/groups", "/fo", "csv", "/nh"]);
    // If it cannot be told, the key would be put where nobody reads it.
    run(ask)
        .await
        .is_none_or(|(said, _)| said.contains("S-1-5-32-544"))
}

/// Remote Login of macOS lets in either all users or those of a group.
async fn may_log_in(user: &str) -> bool {
    const GROUP: &str = "com.apple.access_ssh";
    let mut there = quiet("dscl");
    there.args([".", "-read", &format!("/Groups/{GROUP}")]);
    if !run(there).await.is_some_and(|(_, is_good)| is_good) {
        return true;
    }
    let mut ask = quiet("dseditgroup");
    ask.args(["-o", "checkmember", "-m", user, GROUP]);
    run(ask).await.is_none_or(|(_, is_good)| is_good)
}

/// Who runs murmur here, so who logs in.
pub(super) async fn user() -> Option<String> {
    let name = match cfg!(windows) {
        true => std::env::var("USERNAME").ok(),
        false => {
            let mut ask = quiet("id");
            ask.arg("-un");
            run(ask).await.map(|(said, _)| said.trim().to_owned())
        }
    };
    name.filter(|name| !name.is_empty() && murmur_core::command_problem(name).is_none())
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    command
}

/// What it said, and whether it was content.
async fn run(mut command: Command) -> Option<(String, bool)> {
    let output = timeout(PATIENCE * 3, command.output()).await.ok()?.ok()?;
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    Some((said, output.status.success()))
}

/// What matters of the server's settings. Only what counts for every user is read.
#[derive(Debug, Default, PartialEq, Eq)]
struct Settings {
    port: Option<u16>,
    keys_file: Option<String>,
    keys_off: bool,
}

impl Settings {
    fn read(folder: &Path) -> Self {
        let more = fs::read_dir(folder.join("sshd_config.d")).into_iter();
        let mut more: Vec<_> = more.flatten().flatten().map(|entry| entry.path()).collect();
        more.retain(|path| path.extension().is_some_and(|end| end == "conf"));
        more.sort();
        // Those come first in the settings of all systems that have them.
        more.push(folder.join("sshd_config"));
        let texts: Vec<_> = more.iter().flat_map(fs::read_to_string).collect();
        Self::parse(&texts)
    }

    fn parse(texts: &[String]) -> Self {
        let mut found = Self::default();
        let mut keys = None;
        for text in texts {
            for line in text.lines().map(str::trim) {
                let Some((name, value)) = line.split_once([' ', '\t', '=']) else {
                    continue;
                };
                let value = value.trim_matches(|c: char| c.is_whitespace() || c == '=');
                match name.to_ascii_lowercase().as_str() {
                    // What follows is about some users only.
                    "match" => break,
                    "port" => found.port = found.port.or_else(|| value.parse().ok()),
                    "authorizedkeysfile" => {
                        found.keys_file.get_or_insert_with(|| value.into());
                    }
                    "pubkeyauthentication" => {
                        keys.get_or_insert(value.eq_ignore_ascii_case("no"));
                    }
                    _ => {}
                }
            }
        }
        found.keys_off = keys.unwrap_or(false);
        found
    }
}

/// What the server knows of `expiry-time`: nothing, a day, or a moment in UTC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Expiry {
    None,
    Day,
    Moment,
}

pub(super) fn expiry(server: &str) -> Expiry {
    let version = server.split_once("OpenSSH_");
    let version = version.map(|(_, rest)| rest.trim_start_matches("for_Windows_"));
    let number = |text: &str| text.parse::<u32>().ok();
    let version = version.and_then(|rest| {
        let mut parts = rest.split(|c: char| !c.is_ascii_digit());
        Some((number(parts.next()?)?, number(parts.next()?)?))
    });
    match version {
        Some(version) if version >= (9, 1) => Expiry::Moment,
        Some(version) if version >= (7, 7) => Expiry::Day,
        _ => Expiry::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_setting_counts_and_none_for_some_users() {
        let texts = [
            "# Port 1\nport 2200\nPubkeyAuthentication yes\n".to_owned(),
            "Port 22\nAuthorizedKeysFile\t.ssh/authorized_keys\nPubkeyAuthentication no\n\
             Match User x\nAuthorizedKeysFile /x\n"
                .to_owned(),
        ];
        let expected = Settings {
            port: Some(2200),
            keys_file: Some(".ssh/authorized_keys".into()),
            keys_off: false,
        };
        assert_eq!(Settings::parse(&texts), expected);
        assert!(Settings::parse(&["PubkeyAuthentication=no".into()]).keys_off);
    }

    #[test]
    fn other_places_for_keys_are_noticed() {
        for good in [
            ".ssh/authorized_keys .ssh/authorized_keys2",
            "%h/.ssh/authorized_keys /etc/ssh/authorized_keys.d/%u",
            "/home/%u/.ssh/authorized_keys",
        ] {
            assert!(reads_ours(good, "ana"), "{good}");
        }
        for bad in ["/etc/ssh/keys/%u", "none", ".ssh/keys"] {
            assert!(!reads_ours(bad, "ana"), "{bad}");
        }
    }

    #[test]
    fn versions_know_different_times() {
        for (server, expected) in [
            ("OpenSSH_10.0", Expiry::Moment),
            ("OpenSSH_9.6p1 Ubuntu-3ubuntu13", Expiry::Moment),
            ("OpenSSH_for_Windows_9.5", Expiry::Moment),
            ("OpenSSH_8.9p1", Expiry::Day),
            ("OpenSSH_7.4", Expiry::None),
            ("dropbear_2022.83", Expiry::None),
        ] {
            assert_eq!(expiry(server), expected, "{server}");
        }
    }

    #[test]
    fn nothing_but_a_host_key_is_one() {
        assert_eq!(
            host_key("ssh-ed25519 AAAA root@x\n").unwrap(),
            "ssh-ed25519 AAAA"
        );
        assert_eq!(host_key("ssh-dss AAAA"), None);
        assert_eq!(host_key("ssh-ed25519 AA\"AA"), None);
    }
}
