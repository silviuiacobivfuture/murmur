//! Runs Claude Code with nobody at a terminal.
//!
//! What reaches a command line is fixed text, paths of this machine, the ID of a
//! Claude session that was checked, and random letters. Other accounts can read
//! the arguments of a program, so nothing that somebody wrote is ever in them.

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use murmur_proto::START_KEY;
use serde::Deserialize;
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
    time::timeout,
};

use crate::{
    DaemonError, RoleError,
    profile::{Profile, random},
};

/// What Claude Code shows as the name of the session.
pub(super) const NAME: &str = "Lead";
/// They begin with `OWN_PROMPT`, so that hooks do not take them for the Human's.
const BEGIN: &str = "[murmur] The Human had murmur start this Claude session to lead the work of the \
    other agents. Read the summary that murmur gave to you. Do not repeat or start any work yet. \
    If something in it needs a decision of the Human now, ask with murmur's ask_human tool. \
    Otherwise say in one sentence that you are ready, and finish.";
const WAKE: &str = "[murmur] This Claude session was asleep and has to go on. If messages follow, they \
    are why. Otherwise finish what was open, or just finish.";
/// The file with the settings of Claudes that murmur starts. It must stay, since
/// Claude Code reads it again when it wakes one of them.
const SETTINGS: &str = "start.json";
/// A place for a lead that belongs to no project.
// Its name on disk is from before 0.4.0, since Claude Code trusts it by its path.
const OWN_FOLDER: &str = "orchestrator";
/// The longest that a permission may take, with time for the daemon to deny it.
const PERMISSION_SECONDS: u64 = 660;
/// `claude` returns at once, but may install an update first.
const LIMIT: Duration = Duration::from_secs(45);
/// What a program that ended may still have to say. Something it started can
/// hold the pipe open for good.
const DRAIN: Duration = Duration::from_millis(500);
const MAX_WHY: usize = 200;
/// Belong to the Claude or the service from which the daemon was started.
pub(super) const NOT_INHERITED: [&str; 11] = [
    START_KEY,
    "MURMUR_LAUNCHER",
    "CLAUDECODE",
    "CLAUDE_PID",
    "CLAUDE_PROJECT_DIR",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_ENTRYPOINT",
    "INVOCATION_ID",
    "JOURNAL_STREAM",
    "NOTIFY_SOCKET",
    "MAINPID",
];

type Ask<T> = Arc<dyn Fn() -> T + Send + Sync>;
/// Where `claude` is. It may take a moment.
pub type FindClaude = Ask<Option<PathBuf>>;

/// How a Claude is started on this machine. Whoever runs the daemon knows it.
#[derive(Clone)]
pub struct Starter {
    /// Where `claude` is. It may take a moment.
    pub find: Ask<Option<PathBuf>>,
    /// Whether murmur's plugin is in Claude Code.
    pub has_plugin: Ask<bool>,
    /// The folders that Claude Code trusts, with everything in them.
    pub trusted: Ask<Vec<PathBuf>>,
    /// This program, by its full path.
    pub murmur: PathBuf,
    /// Keeps a Claude running when the service that started it ends. `None` where
    /// that is not needed.
    pub systemd_run: Option<PathBuf>,
}

/// A session in the list of Claude Code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(super) struct Listed {
    /// The short one, for `claude stop`.
    id: Option<String>,
    pub(super) session_id: String,
    pid: Option<u32>,
    status: Option<String>,
    pub(super) name: Option<String>,
    pub(super) cwd: String,
}

impl Listed {
    /// The short ID is the beginning of the long one. For a moment after a session
    /// woke up, the list has another long one for it.
    fn is(&self, session: &str) -> bool {
        let is_short = |id: &String| is_id(id) && session.starts_with(id.as_str());
        self.session_id == session || self.id.as_ref().is_some_and(is_short)
    }

    /// Also if it is open in a terminal.
    pub(super) fn is_running(&self) -> bool {
        self.pid.is_some()
    }

    pub(super) fn is_busy(&self) -> bool {
        self.status.as_deref() == Some("busy")
    }
}

pub(super) fn listed(said: &str) -> Result<Vec<Listed>, DaemonError> {
    let unreadable =
        |_| RoleError::ClaudeFailed("its list of Claude sessions is unreadable".into());
    Ok(serde_json::from_str(said).map_err(unreadable)?)
}

/// Everything that is needed to start one.
pub(super) struct Runner {
    program: PathBuf,
    path: OsString,
    socket: PathBuf,
    settings: PathBuf,
    systemd_run: Option<PathBuf>,
}

/// Creates it, so that the Human can open Claude there once.
pub(super) fn own_folder(data: &Path) -> Result<PathBuf, DaemonError> {
    let folder = data.join(OWN_FOLDER);
    std::fs::create_dir_all(&folder)?;
    Ok(folder)
}

/// Whether this can be an ID of Claude Code, and no option.
pub(super) fn is_id(text: &str) -> bool {
    (6..=64).contains(&text.len())
        && !text.starts_with('-')
        && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

impl Runner {
    /// Finds what it needs and writes the settings.
    pub(super) async fn prepare(
        starter: &Starter,
        data: &Path,
        socket: &Path,
    ) -> Result<Self, DaemonError> {
        let find = starter.find.clone();
        // Can ask the Human's shell.
        let found = tokio::task::spawn_blocking(move || find()).await;
        let program = found.ok().flatten().ok_or(RoleError::ClaudeMissing)?;
        // Hooks and the MCP server start murmur, and `claude` may need its Node.
        let known = std::env::var_os("PATH").unwrap_or_default();
        let own = [&program, &starter.murmur].into_iter();
        let own = own.filter_map(|program| program.parent().map(Path::to_owned));
        let path = std::env::join_paths(own.chain(std::env::split_paths(&known)));
        Profile::open(data)?.save(SETTINGS, &settings(&starter.murmur))?;
        Ok(Self {
            program,
            path: path.map_err(|_| RoleError::ClaudeMissing)?,
            socket: socket.to_owned(),
            settings: data.join(SETTINGS),
            systemd_run: starter.systemd_run.clone(),
        })
    }

    pub(super) async fn is_logged_in(&self) -> bool {
        let mut ask = self.command(&self.program);
        ask.args(["auth", "status"]);
        run(ask).await.is_ok()
    }

    /// Starts one that shows the daemon `key`, and returns its short ID.
    pub(super) async fn begin(&self, folder: &Path, key: &str) -> Result<String, DaemonError> {
        let mut claude = self.apart(folder)?;
        claude
            .env(START_KEY, key)
            .args(["--bg", "--name", NAME, "--permission-mode", "default"])
            .arg("--settings")
            .arg(&self.settings)
            .arg(BEGIN);
        let said = run(claude).await?;
        let id = started_id(&said);
        Ok(id.ok_or_else(|| RoleError::ClaudeFailed("it did not say what it started".into()))?)
    }

    /// Goes on with a session that is not running. It keeps the options it was
    /// started with. If it runs after all, Claude Code starts a copy, and that
    /// is ended again.
    pub(super) async fn wake(&self, session: &str, folder: &Path) -> Result<(), DaemonError> {
        if !is_id(session) {
            return Err(RoleError::ClaudeFailed("the ID is not valid".into()).into());
        }
        let mut claude = self.apart(folder)?;
        claude.args(["--resume", session, "--bg", WAKE]);
        let said = run(claude).await?;
        let Some(id) = started_id(&said).filter(|id| !session.starts_with(id)) else {
            return Ok(());
        };
        let all = self.list().await?;
        let is_copy = |one: &Listed| one.id.as_ref() == Some(&id) && one.session_id != session;
        if all.iter().any(is_copy) {
            self.stop(&id).await?;
        }
        Ok(())
    }

    /// All sessions, also those that ended or sleep.
    pub(super) async fn list(&self) -> Result<Vec<Listed>, DaemonError> {
        let mut claude = self.command(&self.program);
        claude.args(["agents", "--json", "--all"]);
        listed(&run(claude).await?)
    }

    pub(super) async fn find(&self, session: &str) -> Result<Option<Listed>, DaemonError> {
        let mut all = self.list().await?;
        all.retain(|one| one.is(session));
        // One in a terminal and one that sleeps can have the same ID.
        let running = all.iter().position(Listed::is_running);
        Ok((!all.is_empty()).then(|| all.swap_remove(running.unwrap_or(0))))
    }

    pub(super) async fn stop(&self, id: &str) -> Result<(), DaemonError> {
        let mut claude = self.command(&self.program);
        claude.args(["stop", id]);
        run(claude).await.map(|_| ())
    }

    /// `claude` in a folder, so that it outlives this daemon.
    fn apart(&self, folder: &Path) -> Result<Command, DaemonError> {
        let mut command = match &self.systemd_run {
            Some(systemd_run) => {
                let unit = format!("--unit=murmur-claude-{}", letters::<8>()?);
                let mut command = self.command(systemd_run);
                command
                    .args(["--user", "--scope", "--collect", "--quiet", &unit, "--"])
                    .arg(&self.program);
                command
            }
            None => self.command(&self.program),
        };
        command.current_dir(folder);
        Ok(command)
    }

    fn command(&self, program: &Path) -> Command {
        let mut command = Command::new(program);
        for name in NOT_INHERITED {
            command.env_remove(name);
        }
        command
            .env("PATH", &self.path)
            // Its hooks must find this daemon and no other.
            .env("MURMUR_SOCKET", &self.socket)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        command
    }
}

/// For names and keys that nobody can guess.
pub(super) fn letters<const N: usize>() -> Result<String, DaemonError> {
    let bytes = random::<N>()?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Only Claudes that murmur starts get these. All others would start a process
/// for every permission, to no end.
fn settings(murmur: &Path) -> serde_json::Value {
    let hook = |event: &str, seconds: u64| {
        json!([{ "hooks": [{
            "type": "command",
            "command": murmur.to_string_lossy(),
            "args": ["hook", event],
            "timeout": seconds,
        }] }])
    };
    json!({
        "permissions": { "disableBypassPermissionsMode": "disable" },
        "hooks": {
            "SessionStart": hook("handover", 60),
            "PermissionRequest": hook("permission", PERMISSION_SECONDS),
        },
    })
}

/// Reads `backgrounded · 1a2b3c4d`, whatever is around it.
fn started_id(said: &str) -> Option<String> {
    let (_, rest) = said.split_once("backgrounded")?;
    let line = rest.lines().next()?;
    let mut words = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '-');
    words.find(|word| is_id(word)).map(Into::into)
}

/// Runs a command and returns what it said, or why it failed.
pub(super) async fn run(command: Command) -> Result<String, DaemonError> {
    run_with(command, Vec::new()).await
}

/// As `run`, for a program that reads `input`.
pub(crate) async fn run_with(mut command: Command, input: Vec<u8>) -> Result<String, DaemonError> {
    if !input.is_empty() {
        command.stdin(Stdio::piped());
    }
    let failed = |why: &str| DaemonError::from(RoleError::ClaudeFailed(why.into()));
    let mut child = command.spawn().map_err(|e| failed(&e.to_string()))?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    if let Some(mut stdin) = child.stdin.take() {
        // One that ends without reading it says why in its own words.
        tokio::spawn(async move { stdin.write_all(&input).await });
    }
    let (mut said, mut complained) = (Vec::new(), Vec::new());
    let ended = {
        let read = async {
            if let (Some(mut out), Some(mut err)) = (out, err) {
                let _ = tokio::join!(out.read_to_end(&mut said), err.read_to_end(&mut complained));
            }
        };
        tokio::pin!(read);
        let both = async {
            tokio::select! {
                () = &mut read => child.wait().await,
                ended = child.wait() => {
                    let _ = timeout(DRAIN, &mut read).await;
                    ended
                }
            }
        };
        timeout(LIMIT, both).await
    };
    let status = match ended {
        Ok(status) => status.map_err(|e| failed(&e.to_string()))?,
        Err(_) => return Err(failed("it took too long")),
    };
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if status.success() {
        return Ok(text(&said));
    }
    let (complained, said) = (text(&complained), text(&said));
    if [&complained, &said]
        .iter()
        .any(|text| text.contains("not trusted"))
    {
        return Err(RoleError::Untrusted.into());
    }
    let mut lines = complained.lines().chain(said.lines()).map(str::trim);
    let why = lines.find(|line| !line.is_empty());
    let why = why.unwrap_or("it gave no reason").chars();
    let why: String = why.filter(|c| !c.is_control()).take(MAX_WHY).collect();
    Err(failed(&why))
}

#[cfg(test)]
mod tests {
    use murmur_proto::OWN_PROMPT;

    use super::*;

    #[test]
    fn the_id_is_found_in_what_claude_says() {
        for said in [
            "backgrounded · 1a2b3c4d",
            "Note: x\nbackgrounded · 1a2b3c4d · Lead\n  claude attach 1a2b3c4d\n",
            "\u{1b}[2mbackgrounded\u{1b}[0m · 1a2b3c4d\u{1b}[0m",
        ] {
            assert_eq!(started_id(said).as_deref(), Some("1a2b3c4d"), "{said:?}");
        }
        assert_eq!(started_id("backgrounded\n1a2b3c4d"), None);
        assert_eq!(started_id("started 1a2b3c4d"), None);
    }

    #[test]
    fn nothing_but_an_id_is_taken_for_one() {
        assert!(is_id("f0305499-11c1-5252-8f83-b44272c89a39"));
        for bad in [
            "",
            "abc",
            "--settings",
            "abcdef ghi",
            "abcdef;ls",
            "../../abcdef",
        ] {
            assert!(!is_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn hooks_can_tell_these_prompts_from_those_of_the_human() {
        assert!(BEGIN.starts_with(OWN_PROMPT) && WAKE.starts_with(OWN_PROMPT));
    }
}
