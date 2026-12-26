//! `murmur uninstall`: takes murmur off this machine. What can be refused comes
//! first, and every step can be repeated, so a failure leaves nothing stuck.

use std::{
    fs, io,
    path::Path,
    time::{Duration, Instant},
};

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_agent::InstalledClaude;
use murmur_cli::{CliError, Env, Tone, exit};
use murmur_client::Client;
use murmur_proto::{Failure, Request};
use murmur_update::UpdateError;
use serde_json::json;

use crate::{Outcome, hotkeys, plugin_folder};

/// How long the service may take to stop.
const STOP: Duration = Duration::from_secs(15);
const PAUSE: Duration = Duration::from_millis(100);

pub fn command() -> Command {
    let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
    Command::new("uninstall")
        .about("Take murmur off this machine")
        .arg(
            flag("delete-data")
                .help("Also leave the session and delete the history, files, settings and keys"),
        )
        .arg(
            flag("yes")
                .short('y')
                .help("Do not ask. The data is kept unless --delete-data is given"),
        )
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let mut env = Env::real();
    env.json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let given = (matches.get_flag("yes"), matches.get_flag("delete-data"));
    let delete = match agree(&mut env, given) {
        Ok(delete) => delete,
        Err(error) => {
            env.report(&error);
            return Ok(error.exit_code());
        }
    };
    let mut done = Done {
        env,
        removed: Vec::new(),
        left: Vec::new(),
    };
    done.everything(delete).await?;
    done.finish()
}

/// Returns whether the data goes too.
fn agree(env: &mut Env, (yes, delete): (bool, bool)) -> Result<bool, CliError> {
    let folder = murmur_cli::data_folder();
    if !yes {
        env.note(
            "This stops murmur and removes its service, its hotkeys, its Claude Code plugin and \
             the program from this machine. Your other machines keep murmur.",
        );
    }
    env.confirm("Uninstall murmur?", yes)?;
    if yes || delete || !folder.exists() {
        return Ok(delete);
    }
    env.note(&format!(
        "\nThe history, received files, settings and keys are in {}.\n\
         Keep them: murmur continues where it was if you install it again, but whoever can \
         read your files can read them, and this machine stays in the session.\n\
         Delete them: nothing is left here, but it cannot be undone, and if no other machine \
         is in the session, the session is lost.\n\
         Recommended: keep them, unless you are giving this computer away.",
        folder.display()
    ));
    env.agree("Delete them too?", false, "--delete-data")
}

struct Done {
    env: Env,
    removed: Vec<String>,
    /// What the Human still has to do.
    left: Vec<String>,
}

impl Done {
    async fn everything(&mut self, delete: bool) -> Result<(), Failure> {
        if delete {
            self.leave().await?;
        }
        let env = &mut self.env;
        let stopped = env.service.uninstall(env.system.as_mut());
        stopped.map_err(|error| Failure::from(&error))?;
        wait_until_stopped(&env.socket).await?;
        self.removed("the background service");
        self.plugin()?;
        self.hotkeys()?;
        if delete {
            let folder = murmur_cli::data_folder();
            delete_folder(&folder)?;
            self.removed(&format!("the data in {}", folder.display()));
        }
        self.program();
        Ok(())
    }

    fn removed(&mut self, what: &str) {
        let tick = self.env.err_look().paint(Tone::Good, "✓");
        self.env.note(&format!("{tick} Removed {what}"));
        self.removed.push(what.to_owned());
    }

    /// Asks for the PIN if there is one. A daemon that does not run cannot tell
    /// the other machines, which must not keep the data on this one.
    async fn leave(&mut self) -> Result<(), Failure> {
        let status = match murmur_cli::status(&self.env).await {
            Ok(status) => status,
            Err(_) if Client::connect(&self.env.socket).await.is_err() => {
                self.left.push(
                    "murmur was not running, so your other machines still list this one. Remove \
                     it on one of them with `murmur machines remove`."
                        .into(),
                );
                return Ok(());
            }
            Err(failure) => return Err(failure),
        };
        let chosen = self.env.session.take();
        for session in status.sessions {
            self.env.session = Some(session.id);
            murmur_cli::ask(&mut self.env, &Request::Leave).await?;
            self.removed(&format!("this machine from the session {}", session.name));
        }
        self.env.session = chosen;
        Ok(())
    }

    fn plugin(&mut self) -> Result<(), Failure> {
        let folder = plugin_folder();
        if !folder.exists() {
            return Ok(());
        }
        if murmur_agent::uninstall_plugin(&InstalledClaude).is_ok() {
            delete_folder(&folder)?;
            self.removed("the Claude Code plugin");
        } else {
            self.left.push(
                "Claude Code did not remove the plugin. Run `claude plugin uninstall \
                 murmur@murmur`."
                    .into(),
            );
        }
        Ok(())
    }

    fn hotkeys(&mut self) -> Result<(), Failure> {
        if hotkeys::any_installed() {
            hotkeys::take_out()?;
            self.removed("the hotkeys");
        }
        Ok(())
    }

    fn program(&mut self) {
        let files = std::env::current_exe()
            .map_err(|error| error.to_string())
            .and_then(|program| {
                murmur_update::installed_files(&program).map_err(|error| match error {
                    UpdateError::Managed {
                        program, manager, ..
                    } => format!(
                        "The program stays at {}. Remove it with {manager}, which installed it.",
                        program.display()
                    ),
                    UpdateError::BuildFolder(program) => format!(
                        "The program stays at {}, because it was built there.",
                        program.display()
                    ),
                    other => other.to_string(),
                })
            });
        let files = match files {
            Ok(files) => files,
            Err(why) => return self.left.push(why),
        };
        for file in files {
            match fs::remove_file(&file) {
                Ok(()) => self.removed(&file.display().to_string()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                // Windows never deletes a program that is running.
                Err(_) => self
                    .left
                    .push(format!("Delete the program yourself: {}", file.display())),
            }
        }
    }

    fn finish(mut self) -> Outcome {
        self.left
            .push("Claude Code sessions that are open now lose murmur when you close them.".into());
        let result = if self.env.json {
            let report = json!({ "removed": self.removed, "left": self.left });
            self.env.print_json(&report)
        } else {
            let text = format!("murmur is uninstalled.\n{}", self.left.join("\n"));
            self.env.print(&text)
        };
        result.map_err(|error| Failure::from(&error))?;
        Ok(exit::OK)
    }
}

/// One started by hand is not the service's, and would write its files again.
async fn wait_until_stopped(socket: &Path) -> Result<(), Failure> {
    let started = Instant::now();
    while Client::connect(socket).await.is_ok() {
        if started.elapsed() > STOP {
            return Err(Failure {
                code: "uninstall.running".into(),
                message: "murmur is still running".into(),
                why: "`murmur daemon` was started by hand, outside the service".into(),
                fix: "stop it with Ctrl+C in its terminal, then run `murmur uninstall` again"
                    .into(),
            });
        }
        tokio::time::sleep(PAUSE).await;
    }
    Ok(())
}

fn delete_folder(folder: &Path) -> Result<(), Failure> {
    let failed = |why: String| Failure {
        code: "uninstall.files".into(),
        message: format!("{} could not be deleted", folder.display()),
        why,
        fix: "check its permissions, then run `murmur uninstall` again".into(),
    };
    // Without a home folder the path would start wherever the Human is.
    if !folder.is_absolute() {
        return Err(failed("it is not a complete path".into()));
    }
    match fs::remove_dir_all(folder) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(failed(error.to_string())),
        _ => Ok(()),
    }
}
