//! Runs `murmur daemon` in the background through the system's own service
//! manager. The files are made by pure functions, and commands go through
//! `System`, so tests never touch the real one.

mod holders;
mod launchd;
mod systemd;
mod windows;

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Serialize;

use crate::CliError;

pub use launchd::launch_agent;
pub use systemd::systemd_unit;
pub use windows::logon_task;

pub struct Ran {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Runs a program. No shell is involved.
pub trait System: Send {
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<Ran>;

    /// Runs a program that shows its own progress and may ask questions on the
    /// terminal. Returns whether it succeeded.
    fn attach(&mut self, program: &str, args: &[&str]) -> io::Result<bool> {
        self.run(program, args).map(|ran| ran.success)
    }

    /// Programs below the service that keep something on the clipboard, see `holders`.
    fn holders(&mut self) -> Vec<u32> {
        Vec::new()
    }
}

/// The real system.
pub struct Tools;

impl System for Tools {
    fn run(&mut self, program: &str, args: &[&str]) -> io::Result<Ran> {
        let output = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .output()?;
        Ok(Ran {
            success: output.status.success(),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }

    fn attach(&mut self, program: &str, args: &[&str]) -> io::Result<bool> {
        let status = Command::new(program).args(args).status()?;
        Ok(status.success())
    }

    fn holders(&mut self) -> Vec<u32> {
        holders::below_service()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Manager {
    Systemd,
    Launchd,
    TaskScheduler,
}

#[derive(Debug, Clone)]
pub struct Service {
    pub manager: Manager,
    /// The murmur binary to start.
    pub program: PathBuf,
    /// Where the manager looks for this user's files.
    pub folder: PathBuf,
    /// Where murmur may keep files of its own.
    pub data: PathBuf,
    /// The Windows account, as `DOMAIN\name`.
    pub user: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ServiceState {
    /// Starts when the user logs in.
    pub enabled: bool,
    pub running: bool,
    /// The service file differs from what this version would write.
    pub outdated: bool,
    /// Because the Human changed it. Then murmur leaves it as it is.
    pub edited: bool,
    /// The manager's own words, for people who know it.
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Enable,
    /// From the next login on. Nothing starts or ends now.
    EnableLater,
    Disable,
    Start,
    Stop,
    Restart,
    /// Stops it and removes what `Enable` and `Start` wrote.
    Remove,
}

impl Service {
    pub fn current() -> Self {
        let home = env::home_dir().unwrap_or_default();
        let var = |name: &str| env::var_os(name).map(PathBuf::from);
        let absolute = |path: Option<PathBuf>| path.filter(|path| path.is_absolute());
        let (manager, folder, data) = if cfg!(target_os = "macos") {
            (
                Manager::Launchd,
                home.join("Library/LaunchAgents"),
                home.join("Library/Application Support/murmur"),
            )
        } else if cfg!(windows) {
            let data = var("LOCALAPPDATA").unwrap_or(home).join("murmur");
            (Manager::TaskScheduler, data.clone(), data)
        } else {
            let config = absolute(var("XDG_CONFIG_HOME")).unwrap_or_else(|| home.join(".config"));
            let folder = config.join("systemd/user");
            (Manager::Systemd, folder.clone(), folder)
        };
        let user = format!(
            "{}\\{}",
            env::var("USERDOMAIN").unwrap_or_default(),
            env::var("USERNAME").unwrap_or_default()
        );
        Self {
            manager,
            program: env::current_exe().unwrap_or_else(|_| "murmur".into()),
            folder,
            data,
            user,
        }
    }

    pub fn apply(&self, action: Action, system: &mut dyn System) -> Result<(), CliError> {
        match self.manager {
            Manager::Systemd => systemd::apply(self, action, system),
            Manager::Launchd => launchd::apply(self, action, system),
            Manager::TaskScheduler => windows::apply(self, action, system),
        }
    }

    /// Stops the service and removes it from the system.
    pub fn uninstall(&self, system: &mut dyn System) -> Result<(), CliError> {
        self.apply(Action::Remove, system)
    }

    pub fn state(&self, system: &mut dyn System) -> Result<ServiceState, CliError> {
        match self.manager {
            Manager::Systemd => systemd::state(self, system),
            Manager::Launchd => launchd::state(self, system),
            Manager::TaskScheduler => windows::state(self, system),
        }
    }

    /// The program path, which must survive being written to a text file.
    fn program(&self) -> Result<&str, CliError> {
        self.program
            .to_str()
            .filter(|path| !path.chars().any(char::is_control))
            .ok_or_else(|| {
                CliError::ServiceFailed(format!(
                    "the path {} has characters a service file cannot hold",
                    self.program.display()
                ))
            })
    }
}

/// Runs a manager command and returns its output, whether or not it succeeded.
fn ask(system: &mut dyn System, program: &str, args: &[&str]) -> Result<Ran, CliError> {
    system
        .run(program, args)
        .map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => {
                CliError::ServiceUnsupported(format!("the `{program}` command was not found"))
            }
            _ => CliError::ServiceFailed(format!("{program}: {error}")),
        })
}

fn must(system: &mut dyn System, program: &str, args: &[&str]) -> Result<(), CliError> {
    let ran = ask(system, program, args)?;
    if ran.success {
        return Ok(());
    }
    let detail = [&ran.stderr, &ran.stdout]
        .into_iter()
        .map(|text| text.trim())
        .find(|text| !text.is_empty())
        .unwrap_or("it gave no reason");
    Err(CliError::ServiceFailed(format!("{program}: {detail}")))
}

/// Writes the service file, unless the Human changed it. All versions wrote the same text, only
/// the paths in it differ, so `is_ours` can tell.
fn install(path: &Path, new: &str, is_ours: impl Fn(&str) -> bool) -> Result<(), CliError> {
    match fs::read_to_string(path) {
        Ok(old) if !is_ours(&old) => Ok(()),
        _ => write(path, new.as_bytes()),
    }
}

fn write(path: &Path, contents: &[u8]) -> Result<(), CliError> {
    let failed = |error: io::Error| CliError::ServiceFailed(format!("{}: {error}", path.display()));
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    fs::write(path, contents).map_err(failed)
}

fn remove(path: &Path) -> Result<(), CliError> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(CliError::ServiceFailed(
            format!("{}: {error}", path.display()),
        )),
        _ => Ok(()),
    }
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
