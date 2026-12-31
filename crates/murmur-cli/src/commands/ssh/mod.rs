//! `murmur ssh`: a terminal on another machine of this Human, and commands that an
//! agent asks for.

mod client;
mod doctor;
mod key;

use std::{path::PathBuf, time::Duration};

use murmur_client::{ClientError, Listener};
use murmur_core::{Label, show_command};
use murmur_proto::{
    Change, ChangeAsk, Failure, Ran, Reply, Request, RunResult, Sender, SshAsk, SshInfo, SshProblem,
};
use tokio::time::{Instant, sleep};

pub use doctor::examine;

use self::{
    client::{Known, NO_CONNECTION, Target},
    key::OneKey,
};
use super::{Outcome, finish, success};
use crate::{
    CliError, Env,
    args::Ssh,
    daemon::Daemon,
    error::exit,
    interrupt::Interrupt,
    refused::Refused,
    text::{clean, clean_lines},
};

/// How long `ssh` has to finish the login after the signature.
const LOGIN: Duration = Duration::from_secs(3);
/// How long an agent waits for the Human and the command.
const PATIENCE: Duration = Duration::from_secs(20 * 60);
const STEP_MILLIS: u32 = 10_000;

impl From<SshProblem> for CliError {
    fn from(problem: SshProblem) -> Self {
        Self::Client(ClientError::Refused(Failure::from(&problem)))
    }
}

pub async fn run(env: &mut Env, args: Ssh) -> Outcome {
    let machine: Label = args.machine.parse()?;
    if args.ask {
        return ask(env, machine, args).await;
    }
    if args.check {
        return check(env, machine).await;
    }
    // An agent must not get a shell there, nor choose who does. `--ask` is for them.
    if env.inside_claude {
        return Err(Refused::ByHand.into());
    }
    if args.allow {
        return allow(env, machine, &args).await;
    }
    if args.forbid {
        let done = format!("murmur opens {machine} no more. Connections that are open stay.");
        let request = Request::Ssh(SshAsk::Allow {
            machine,
            allowed: false,
            port: None,
            before: None,
        });
        return super::perform(env, &request, &done).await;
    }
    if args.window {
        let on = args.on.as_deref().map(str::parse::<Label>).transpose()?;
        let place = on.as_ref().map_or("this machine".into(), Label::to_string);
        let done = format!(
            "murmur asked {place} to open a terminal. If none opens, run `murmur doctor` there."
        );
        let request = Request::Ssh(SshAsk::Window { machine, on });
        return super::perform(env, &request, &done).await;
    }
    let keep_open = args.keep_open;
    let ended = connect(env, machine, args).await;
    if let (true, Err(error)) = (keep_open && env.can_ask(), &ended) {
        env.report(error);
        let _ = env.ask_line("Press Enter to close this window. ", "Enter", "nothing");
        return Ok(error.exit_code());
    }
    ended
}

async fn look(env: &mut Env, daemon: &mut Daemon, machine: &Label) -> Result<SshInfo, CliError> {
    let machine = machine.clone();
    let request = Request::Ssh(SshAsk::Look { machine });
    match daemon.request(env, &request).await? {
        Reply::Ssh(info) => Ok(info),
        _ => Err(CliError::UnexpectedReply),
    }
}

async fn check(env: &mut Env, machine: Label) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let info = look(env, &mut daemon, &machine).await?;
    if env.json {
        env.print_json(&info)?;
        return Ok(exit::OK);
    }
    let server = info.server.as_deref().map_or("none answers".into(), clean);
    let allowed = match (info.allowed, info.is_paused) {
        (false, _) => format!("not yet; run `murmur ssh {machine} --allow`"),
        (true, true) => "paused, because the PIN changed".into(),
        (true, false) => "yes".into(),
    };
    let address = info
        .address
        .map_or("this machine".into(), |ip| ip.to_string());
    let lines = [
        format!("SSH server     {server}"),
        format!("Address        {address}, port {}", info.port),
        format!("User           {}", clean(&info.user)),
        format!("murmur may     {allowed}"),
    ];
    env.print(&lines.join("\n"))?;
    match info.problem {
        Some(problem) => {
            env.warn(&problem);
            Ok(exit::FAILED)
        }
        None => Ok(exit::OK),
    }
}

/// The one yes for a machine, with all that it means.
async fn allow(env: &mut Env, machine: Label, args: &Ssh) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let info = look(env, &mut daemon, &machine).await?;
    let done = grant(env, &mut daemon, &info, args).await?;
    if env.json {
        return finish(env, &Reply::Done, "");
    }
    env.print(&done)?;
    // It is allowed, but cannot work yet.
    let info = look(env, &mut daemon, &machine).await?;
    if let Some(problem) = info.problem {
        env.warn(&problem);
    }
    Ok(exit::OK)
}

async fn grant(
    env: &mut Env,
    daemon: &mut Daemon,
    info: &SshInfo,
    args: &Ssh,
) -> Result<String, CliError> {
    let (machine, user) = (&info.machine, clean(&info.user));
    env.note(&format!(
        "If you let murmur open {machine}:\n\
         - Whoever knows the PIN can work there as {user}, from each of your machines.\n\
         - Your agents can ask for single commands there. You see and answer each one.\n\
         - For each connection, murmur puts one line in ~/.ssh/authorized_keys there. It \
         takes the line out after at most 60 seconds, and changes no other line.\n\
         To end this, run `murmur ssh {machine} --forbid`."
    ));
    env.confirm(&format!("Let murmur open {machine}?"), args.yes)?;
    let before = match info.is_paused {
        true => env.pin("The PIN from before it changed: ")?,
        false => None,
    };
    let request = Request::Ssh(SshAsk::Allow {
        machine: machine.clone(),
        allowed: true,
        port: args.port,
        before,
    });
    daemon.perform(env, &request).await?;
    Ok(success(env, &format!("murmur can open {machine} now.")))
}

async fn connect(env: &mut Env, machine: Label, args: Ssh) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let mut info = look(env, &mut daemon, &machine).await?;
    let target = Target::of(&info).ok_or(SshProblem::Here)?;
    let folder = tempfile::tempdir().map_err(|error| SshProblem::Failed(error.to_string()))?;
    let failed = |error: std::io::Error| CliError::from(SshProblem::Failed(error.to_string()));
    let known = Known::write(folder.path(), &machine, &info.host_keys).map_err(failed)?;
    if !args.fresh {
        if let Some(own) = target.find_own(known.as_ref()).await? {
            let code = client::run(own, &machine, &args.command, args.terminal).await?;
            return Ok(as_exit(code));
        }
        if args.own {
            return Err(SshProblem::Refused(machine.to_string()).into());
        }
    }
    if let Some(problem) = info.problem {
        return Err(CliError::Client(ClientError::Refused(problem)));
    }
    if !info.allowed && env.can_ask() {
        let done = grant(env, &mut daemon, &info, &args).await?;
        env.note(&done);
        info.allowed = true;
    }
    let known = known.ok_or(SshProblem::NoHostKey)?;
    let key = OneKey::new().ok_or(SshProblem::BadKey)?;
    let request = Request::Ssh(SshAsk::Connect {
        machine: machine.clone(),
        key: key.public(),
    });
    let Reply::SshAccess(access) = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    let agent = agent_path(folder.path());
    let listener = Listener::bind(&agent).await?;
    let serving = tokio::spawn(key.clone().serve(listener, access.user.clone()));
    // Ctrl+C is for the program there. What is here must still be put away.
    let _interrupt = Interrupt::watch();
    let ssh = client::run(
        target.fresh(&known, &agent),
        &machine,
        &args.command,
        args.terminal,
    );
    let close = Request::Ssh(SshAsk::Close {
        machine: machine.clone(),
        id: access.id,
    });
    // As soon as the login is through, so the line there is gone within seconds.
    let ended = {
        tokio::pin!(ssh);
        let is_in = async {
            key.used.notified().await;
            sleep(LOGIN).await;
        };
        tokio::select! {
            ended = &mut ssh => {
                let _ = daemon.request(env, &close).await;
                ended
            }
            () = is_in => {
                // If this fails, the other machine does it by itself.
                let (_, ended) = tokio::join!(daemon.request(env, &close), &mut ssh);
                ended
            }
        }
    };
    serving.abort();
    let code = ended?;
    if code == NO_CONNECTION && !key.is_used() {
        return Err(match key.was_listed() {
            true => SshProblem::Refused(machine.to_string()),
            false => SshProblem::Closed {
                address: target.address.to_string(),
                port: target.port,
            },
        }
        .into());
    }
    Ok(as_exit(code))
}

fn agent_path(folder: &std::path::Path) -> PathBuf {
    match folder.file_name() {
        // A pipe is in no folder. The name is random.
        Some(name) if cfg!(windows) => {
            format!(r"\\.\pipe\murmur-ssh-{}", name.to_string_lossy()).into()
        }
        _ => folder.join("agent"),
    }
}

/// The same as `ssh` itself would end with.
fn as_exit(code: i32) -> u8 {
    u8::try_from(code & 0xff).unwrap_or(exit::FAILED)
}

/// One command, which the Human allows or not. For agents, and for scripts.
async fn ask(env: &mut Env, machine: Label, args: Ssh) -> Outcome {
    let mut daemon = Daemon::connect(env).await?;
    let request = Request::Change(ChangeAsk::Ask {
        from: Sender::User,
        change: Change::Run {
            machine,
            // As `ssh` does it.
            command: args.command.join(" "),
            folder: args.folder,
            user: String::new(),
        },
        why: args.why.unwrap_or_default(),
    });
    let Reply::ChangeWaits { change } = daemon.request(env, &request).await? else {
        return Err(CliError::UnexpectedReply);
    };
    if let Some(Change::Run {
        machine, command, ..
    }) = &change.change
    {
        let command = show_command(command);
        env.note(&format!(
            "Waiting for the Human to allow this on {machine}: {command}"
        ));
    }
    if let Some(blocked) = &change.blocked {
        env.warn(blocked);
    }
    let end = Instant::now() + PATIENCE;
    loop {
        let request = Request::Ssh(SshAsk::Result {
            id: change.id,
            wait_ms: STEP_MILLIS,
        });
        let ran = match daemon.request(env, &request).await? {
            Reply::Ran(ran) => ran,
            _ => return Err(CliError::UnexpectedReply),
        };
        match ran {
            Ran::Waiting | Ran::Running if Instant::now() < end => {}
            Ran::Done(done) => return show(env, &done),
            Ran::Failed { failure } => {
                return Err(CliError::Client(ClientError::Refused(failure)));
            }
            Ran::Refused => {
                env.note("The Human said no. Do not ask for the same again.");
                return Ok(exit::DECLINED);
            }
            Ran::Waiting | Ran::Running => {
                env.note("There is no result yet. The request stays open.");
                return Ok(exit::FAILED);
            }
        }
    }
}

fn show(env: &mut Env, done: &RunResult) -> Outcome {
    if env.json {
        env.print_json(done)?;
    } else {
        if !done.output.is_empty() {
            env.write_raw(clean_lines(&done.output).as_bytes())?;
        }
        if !done.errors.is_empty() {
            env.note(&clean_lines(&done.errors));
        }
        if done.too_long {
            env.note("The command took more than ten minutes, so murmur ended it.");
        }
    }
    Ok(done.code.map_or(exit::FAILED, as_exit))
}
