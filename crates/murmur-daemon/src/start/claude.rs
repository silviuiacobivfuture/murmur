//! Runs Claude Code, in the background or for a window.
//!
//! What reaches a command line is fixed text, paths of this machine, the ID of a
//! Claude session that was checked, random letters, and the names of an agent and
//! of a model, which have only a few characters. Other accounts can read the
//! arguments of a program, so no other text that somebody wrote is ever in them, and
//! no key.

use std::{
    ffi::{OsStr, OsString},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

use murmur_proto::{MAX_MODEL, START_KEY, Secret, StartRun};
use serde_json::json;
use tokio::process::Command;

use super::{
    open::{Listed, listed},
    run::{run, started_id},
    state::What,
};
use crate::{
    DaemonError, RoleError, StartError,
    profile::{Profile, random},
};

/// What Claude Code shows as the name of the session.
pub(super) const LEAD: &str = "Lead";
/// They begin with `OWN_PROMPT`, so that hooks do not take them for the Human's.
const BEGIN: &str = "[murmur] The Human had murmur start this Claude session to lead the work of the \
    other agents. Read the summary that murmur gave to you. Do not repeat or start any work yet. \
    If something in it needs a decision of the Human now, ask with murmur's ask_human tool. \
    Otherwise say in one sentence that you are ready, and finish.";
const BEGIN_AGENT: &str = "[murmur] The Human had murmur start this Claude session as an agent. Do not \
    start any work yet. Say in one sentence that you are ready, and finish.";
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
/// Belong to the Claude or the service from which the daemon was started.
pub const NOT_INHERITED: [&str; 11] = [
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
    /// The folders where somebody worked with Claude Code, the last one first.
    pub recent: Ask<Vec<PathBuf>>,
    /// The Human's home folder.
    pub home: Option<PathBuf>,
    /// This program, by its full path.
    pub murmur: PathBuf,
    /// Whether a Claude without a window keeps running here when murmur ends, and has
    /// its login. Only where that is proven.
    pub background: bool,
    /// Keeps a Claude running when the service that started it ends. `None` where
    /// that is not needed.
    pub systemd_run: Option<PathBuf>,
}

/// Everything that is needed to start one.
pub(super) struct Runner {
    program: PathBuf,
    /// The folders of `claude` and of murmur.
    own: Vec<PathBuf>,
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

/// What Claude Code can take for a model. It must not look like an option.
pub(super) fn check_model(model: &str) -> Result<&str, StartError> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || "-._:/[]@".contains(c);
    let is_good = model.starts_with(|c: char| c.is_ascii_alphanumeric())
        && model.len() <= MAX_MODEL
        && model.chars().all(is_plain);
    is_good.then_some(model).ok_or(StartError::Model)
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
        let own: Vec<_> = own
            .filter_map(|program| program.parent().map(Path::to_owned))
            .collect();
        let all = own.iter().cloned().chain(std::env::split_paths(&known));
        let path = std::env::join_paths(all);
        Profile::open(data)?.save(SETTINGS, &settings(&starter.murmur))?;
        Ok(Self {
            program,
            own,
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

    /// The options of a Claude, in the background or not. A resumed one in a window
    /// gets no prompt, since somebody sits there.
    fn options(&self, what: &What, window: bool) -> Result<Vec<OsString>, DaemonError> {
        let mut options: Vec<OsString> = Vec::new();
        let mut add = |all: &[&str]| options.extend(all.iter().map(OsString::from));
        let (model, prompt) = match what {
            What::Lead { model, .. } => {
                add(&["--name", LEAD]);
                (model, BEGIN)
            }
            What::New(agent) => {
                if let Some(name) = &agent.name {
                    add(&["--name", name.as_str()]);
                }
                (&agent.model, BEGIN_AGENT)
            }
            What::Again { claude_session, .. } | What::Show { claude_session, .. } => {
                if !is_id(claude_session) {
                    return Err(RoleError::ClaudeFailed("the ID is not valid".into()).into());
                }
                add(&["--resume", claude_session]);
                (&None, if window { "" } else { WAKE })
            }
        };
        if let Some(model) = model {
            add(&["--model", check_model(model)?]);
        }
        add(&["--permission-mode", "default", "--settings"]);
        options.push(self.settings.clone().into());
        if !prompt.is_empty() {
            options.push(prompt.into());
        }
        Ok(options)
    }

    /// Starts one that shows the daemon `key`, and returns its short ID.
    pub(super) async fn begin(
        &self,
        what: &What,
        folder: &Path,
        key: &str,
    ) -> Result<String, DaemonError> {
        let options = self.options(what, false)?;
        let mut claude = self.apart(folder)?;
        claude.env(START_KEY, key).arg("--bg").args(options);
        let said = run(claude).await?;
        let id = started_id(&said);
        Ok(id.ok_or_else(|| RoleError::ClaudeFailed("it did not say what it started".into()))?)
    }

    /// The same for the program in a window. With `shown`, the short ID of one in the
    /// background, the window only shows that one.
    pub(super) fn in_window(
        &self,
        what: &What,
        folder: &Path,
        key: &str,
        shown: Option<&str>,
    ) -> Result<StartRun, DaemonError> {
        let options = match shown {
            Some(id) => vec!["attach".into(), id.into()],
            None => self.options(what, true)?,
        };
        let text = |text: &OsStr| {
            let text = text.to_str().map(String::from);
            text.ok_or(DaemonError::from(RoleError::Folder))
        };
        let own = self.own.iter().map(|folder| text(folder.as_os_str()));
        Ok(StartRun {
            program: text(self.program.as_os_str())?,
            arguments: options
                .iter()
                .map(|one| text(one))
                .collect::<Result<_, _>>()?,
            folder: text(folder.as_os_str())?,
            key: Secret(if shown.is_none() {
                key.into()
            } else {
                String::new()
            }),
            path: own.collect::<Result<_, _>>()?,
            own: shown.is_none(),
        })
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
pub(crate) fn letters<const N: usize>() -> Result<String, DaemonError> {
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

#[cfg(test)]
mod tests {
    use murmur_proto::OWN_PROMPT;

    use super::*;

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
        assert!(
            [BEGIN, BEGIN_AGENT, WAKE]
                .iter()
                .all(|one| one.starts_with(OWN_PROMPT))
        );
    }

    #[test]
    fn a_model_is_no_option_and_no_command() {
        for good in [
            "opus",
            "claude-opus-5-6",
            "sonnet[1m]",
            "us.anthropic.claude:0",
        ] {
            assert_eq!(check_model(good), Ok(good));
        }
        for bad in ["", "--settings", "a b", "a;b", "$(x)", "a\nb", "a\"b"] {
            assert_eq!(check_model(bad), Err(StartError::Model), "{bad:?}");
        }
    }
}
