//! The murmur program: the command line, plus the commands that need more than
//! the daemon's local API.

mod background;
mod begin;
mod clip;
mod companion;
mod hotkeys;
mod launch;
mod local;
mod page;
mod settings;
mod spread;
mod started;
mod typed;
mod uninstall;
mod update;
mod welcome;

use std::{
    io::Write,
    path::PathBuf,
    process::{Command as Process, ExitCode, Stdio},
};

use clap::{Arg, ArgAction, ArgMatches, Command};
use murmur_agent::{Answer, Context, InstalledClaude};
use murmur_cli::{Env, Extra, exit};
use murmur_core::Diagnostic;
use murmur_proto::Failure;
use tokio::runtime::Builder;

/// Every command here ends with an exit code or with something to explain.
type Outcome = Result<u8, Failure>;

fn main() -> ExitCode {
    // Arguments that are not text belong to no option checked here.
    let arguments: Vec<_> = std::env::args_os()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    #[cfg(unix)]
    if let [_, helper, shell] = &arguments[..]
        && helper == murmur_daemon::TERMINAL_HELPER
    {
        // Before there is any thread, since it becomes the shell.
        let error = murmur_daemon::enter_terminal(shell.as_ref());
        eprintln!("murmur could not start {shell}: {error}");
        return ExitCode::from(exit::FAILED);
    }
    let started = runtime(&arguments).enable_all().build();
    let runtime = match started {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("murmur could not start: {error}");
            return ExitCode::from(exit::FAILED);
        }
    };
    runtime.block_on(async {
        match for_claude(&arguments) {
            Some(ForClaude::Hook(event)) => {
                ExitCode::from(finish(murmur_agent::run_hook(event, &context()).await).await)
            }
            Some(ForClaude::Mcp) => ExitCode::from(ended(mcp().await)),
            None => command(&arguments).await,
        }
    })
}

/// What Claude Code runs, at every step of every agent.
enum ForClaude<'a> {
    Hook(&'a str),
    Mcp,
}

/// These need nothing of the command line, whose preparation takes longer than
/// all that they do. Anything unusual is left to it.
fn for_claude(arguments: &[String]) -> Option<ForClaude<'_>> {
    match arguments {
        [_, hook, event] if hook == "hook" && !event.starts_with('-') => {
            Some(ForClaude::Hook(event))
        }
        [_, mcp] if mcp == "mcp" => Some(ForClaude::Mcp),
        _ => None,
    }
}

/// Threads take longer to start and end than most commands take to run.
fn runtime(arguments: &[String]) -> Builder {
    const LONG: [&str; 3] = ["daemon", "desktop", "ui"];
    if for_claude(arguments).is_some() {
        return Builder::new_current_thread();
    }
    let mut builder = Builder::new_multi_thread();
    let command = arguments.get(1).map(String::as_str);
    if !command.is_some_and(|command| LONG.contains(&command)) {
        builder.worker_threads(2);
    }
    builder
}

async fn command(arguments: &[String]) -> ExitCode {
    if hotkeys::test::caught(arguments) {
        return ExitCode::SUCCESS;
    }
    show_missed_notices();
    let mut env = Env::real();
    env.more_follows = welcome::wanted(arguments);
    let command = arguments.get(1).map(String::as_str);
    if matches!(command, None | Some("doctor" | "fix" | "setup")) {
        equip(&mut env);
    }
    let code = murmur_cli::run_with(std::env::args_os(), extras(), &mut env).await;
    if code == exit::OK
        && env.more_follows
        && let Some(status) = env.entered.take()
    {
        let goes_on = tokio::task::block_in_place(|| welcome::offer(&mut env, &status));
        if goes_on && let Err(error) = murmur_cli::lead_on(&mut env).await {
            env.report(&error);
        }
    }
    ExitCode::from(code)
}

/// What only this program can find out, for the checks.
fn equip(env: &mut Env) {
    if let Some(claude) = murmur_agent::find_claude() {
        env.claude = claude.to_string_lossy().into_owned();
    }
    env.has_plugin = murmur_agent::is_plugin_installed();
    env.hotkeys = |daemon_runs| tokio::task::block_in_place(|| hotkeys::report(daemon_runs));
}

fn extras() -> Vec<Extra> {
    let command = |name: &'static str, about: &'static str| Command::new(name).about(about);
    let hidden = |name: &'static str| Command::new(name).hide(true);
    let flag = |name: &'static str| Arg::new(name).long(name).action(ArgAction::SetTrue);
    let on_error = Arg::new("notify")
        .long("notify")
        .action(ArgAction::SetTrue)
        .help("Report the result as a notification, for use with hotkeys");
    let words = Arg::new("arguments").num_args(0..);
    vec![
        extra(
            command(
                "copy",
                "Share what this machine's clipboard holds with your other machines",
            )
            .arg(
                Arg::new("secret")
                    .long("secret")
                    .action(ArgAction::SetTrue)
                    .help("Share it even if a password manager marked it as secret"),
            )
            .arg(
                flag("add").help("Add the files to those copied before, instead of replacing them"),
            )
            .arg(on_error.clone()),
            clip::copy,
        ),
        extra(
            command(
                "paste",
                "Put what you copied last, on any machine, on this one's clipboard",
            )
            .arg(flag("continue").help("Continue the paste that was interrupted"))
            .arg(
                flag("forget")
                    .conflicts_with("continue")
                    .help("Give up the paste that was interrupted"),
            )
            .arg(on_error.clone()),
            clip::paste,
        ),
        extra(
            command("ui", "Open murmur's window, or its page in your browser")
                .arg(flag("page").help("Open the page in your browser instead of the window"))
                .arg(flag("toggle").help("Hide the window if it is in front, as the hotkey does"))
                .arg(
                    Arg::new("at")
                        .long("at")
                        .value_parser(["middle", "edge"])
                        .conflicts_with_all(["page", "toggle"])
                        .help("Open the window in the middle or at the right edge, from now on"),
                )
                .arg(on_error),
            window,
        ),
        extra(hotkeys::command(), hotkeys::run),
        extra(settings::command(), settings::run),
        extra(plugin_command(), plugin),
        extra(update::command(), update::run),
        extra(uninstall::command(), uninstall::run),
        extra(launch::command(), launch::run),
        extra(command("version", "Show the version of murmur"), version),
        extra(
            command("bar", "Print one line for a status bar"),
            companion::bar,
        ),
        extra(background::command(), background::run),
        extra(
            command(
                "desktop",
                "Show notifications in this desktop session, and open windows for new agents",
            ),
            companion::run,
        ),
        extra(
            hidden(companion::terminal::STARTED).arg(words.clone()),
            started::run,
        ),
        extra(local::command(), local::run),
        extra(hidden("hold"), clip::hold),
        extra(hidden("keys"), hotkeys::listener::run),
        extra(
            command("mcp", "Serve Claude Code over standard input and output"),
            |_| mcp(),
        ),
        Extra::new(hidden("hook").arg(words.clone()), |matches| async move {
            let event = arguments(&matches).join(" ");
            finish(murmur_agent::run_hook(&event, &context()).await).await
        }),
        Extra::new(
            hidden("skill").arg(words.allow_hyphen_values(true)),
            |matches| async move {
                let given = arguments(&matches);
                finish(typed::run(&given).await.into()).await
            },
        ),
    ]
}

fn extra<F, T>(command: Command, run: F) -> Extra
where
    F: FnOnce(ArgMatches) -> T + 'static,
    T: Future<Output = Outcome> + 'static,
{
    Extra::new(command, |matches| async move {
        let notify = matches!(matches.try_get_one::<bool>("notify"), Ok(Some(true)));
        let outcome = run(matches).await;
        let problem = outcome.as_ref().err().filter(|_| notify).cloned();
        let code = ended(outcome);
        if let Some(failure) = problem {
            companion::show_problem(failure);
        }
        code
    })
}

fn ended(outcome: Outcome) -> u8 {
    outcome.unwrap_or_else(|failure| {
        Env::real().warn(&failure);
        exit::FAILED
    })
}

fn failure(error: &impl Diagnostic) -> Failure {
    Failure::from(error)
}

fn arguments(matches: &ArgMatches) -> Vec<String> {
    let values = matches.get_many::<String>("arguments");
    values.unwrap_or_default().cloned().collect()
}

fn context() -> Context {
    Context::from_env(murmur_client::default_path())
}

/// Hooks tell Claude Code what to do through these exact bytes and codes.
async fn finish(answer: Answer) -> u8 {
    let output = &answer.output;
    let code = output.code;
    let print = || {
        let mut stdout = std::io::stdout();
        stdout.write_all(output.stdout.as_bytes())?;
        stdout.flush()?;
        std::io::stderr().write_all(output.stderr.as_bytes())
    };
    // If Claude Code is gone, nobody read the messages in it.
    if print().is_ok() {
        answer.printed().await;
    }
    code
}

async fn mcp() -> Outcome {
    let served = murmur_agent::serve_mcp(context()).await;
    served.map(|()| exit::OK).map_err(|error| error.failure())
}

async fn version(matches: ArgMatches) -> Outcome {
    let version = env!("CARGO_PKG_VERSION");
    let mut env = Env::real();
    env.json = matches!(matches.try_get_one::<bool>("json"), Ok(Some(true)));
    let shown = if env.json {
        env.print_json(&serde_json::json!({ "version": version }))
    } else {
        env.print(&format!("murmur {version}"))
    };
    shown.map(|()| exit::OK).map_err(|error| failure(&error))
}

async fn window(matches: ArgMatches) -> Outcome {
    let clicked = matches.get_flag("notify");
    if matches.get_flag("page") || !murmur_window::is_possible() {
        return page::open(&mut Env::real(), !clicked).await;
    }
    let wish = if matches.get_flag("toggle") {
        murmur_window::Wish::Toggle
    } else {
        murmur_window::Wish::Show
    };
    let home = std::env::home_dir().unwrap_or_default();
    let options = murmur_window::Options {
        socket: murmur_client::default_path(),
        preferences: Some(murmur_cli::data_folder().join("window.json")),
        downloads: home.join("Downloads"),
        hotkeys: hotkeys::for_window(),
    };
    let wish = match matches.get_one::<String>("at").map(String::as_str) {
        None => wish,
        Some(at) => {
            let at = match at {
                "middle" => murmur_window::At::Middle,
                _ => murmur_window::At::Edge,
            };
            murmur_window::remember(at, &options).map_err(|error| failure(&error))?;
            if murmur_window::i3_is_running() {
                Env::real().note("Saved, but i3 decides itself where the window is.");
            }
            murmur_window::Wish::Anew
        }
    };
    match murmur_window::run(options, wish) {
        Ok(_) => Ok(exit::OK),
        // Such as without a graphics driver. The page needs only a browser.
        Err(murmur_window::WindowError::Open(why)) => {
            let mut env = Env::real();
            env.note(&format!(
                "The window could not be opened ({why}). Opening murmur's page instead."
            ));
            page::open(&mut env, !clicked).await
        }
        Err(error) => Err(failure(&error)),
    }
}

fn plugin_command() -> Command {
    Command::new("plugin")
        .about("Add murmur to Claude Code, or take it out")
        .subcommand_required(true)
        .arg_required_else_help(true)
        .subcommand(Command::new("install").about("Install or update the Claude Code plugin"))
        .subcommand(Command::new("remove").about("Remove the Claude Code plugin"))
}

async fn plugin(matches: ArgMatches) -> Outcome {
    let done = if matches.subcommand_name() == Some("install") {
        install_plugin()?
    } else {
        murmur_agent::uninstall_plugin(&InstalledClaude).map_err(|error| error.failure())?;
        "Removed from Claude Code."
    };
    println!("{done}");
    Ok(exit::OK)
}

fn plugin_folder() -> PathBuf {
    murmur_cli::data_folder().join("plugin")
}

fn install_plugin() -> Result<&'static str, Failure> {
    let folder = plugin_folder();
    let program = std::env::current_exe().unwrap_or_else(|_| "murmur".into());
    murmur_agent::install_plugin(&InstalledClaude, &folder, &program)
        .map_err(|error| error.failure())?;
    Ok("Installed. Start a new Claude Code session and run /murmur in it.")
}

/// Starts this program again, in the background and without a terminal.
fn start_again(argument: &str) -> std::io::Result<Process> {
    let mut process = Process::new(std::env::current_exe()?);
    process
        .arg(argument)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(process)
}

/// Prints what no other channel could show, but only to people.
fn show_missed_notices() {
    use std::io::IsTerminal;
    let first = std::env::args().nth(1).unwrap_or_default();
    let for_programs = [
        "bar", "daemon", "desktop", "hold", "hook", "local", "mcp", "skill",
    ];
    if for_programs.contains(&first.as_str()) || !std::io::stderr().is_terminal() {
        return;
    }
    if let Ok(notices) = murmur_desktop::notify::take_pending(&companion::notices()) {
        for notice in notices {
            eprintln!("{notice}");
        }
    }
}
