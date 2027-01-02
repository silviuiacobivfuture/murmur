//! `murmur local`: what the daemon asks of this program for the Human, who is at another
//! machine or at the page. It reads a `LocalAsk` and ends with a line that has the
//! answer. What it prints before is for people, and travels with the answer.

use std::{process::Stdio, sync::Arc, time::Duration};

use clap::{Arg, ArgMatches, Command};
use murmur_cli::{
    Env,
    afar::{self, Then},
    exit,
};
use murmur_desktop::{DesktopError, hotkeys::Place, overlay::is_possible};
use murmur_proto::{Failure, LocalAsk, LocalPlace, LocalReply};
use tokio::io::AsyncWriteExt;

use crate::{
    Outcome, clip, companion, equip, failure, hotkeys, settings, spread, start_again, update,
};

const NAME: &str = "local";
/// The answer gets to the Human first.
const AFTER: Duration = Duration::from_secs(2);

type Desktop = Option<Vec<(String, String)>>;
type Answer = Result<LocalReply, Failure>;

pub fn command() -> Command {
    let then = Arg::new("then").value_parser(["restart", "enable", "rollback"]);
    Command::new(NAME).hide(true).arg(then)
}

/// For the daemon. `desktop` finds out what the program has to know about it.
pub fn program<F>(desktop: fn() -> F) -> murmur_daemon::Program
where
    F: Future<Output = Desktop> + Send + 'static,
{
    Arc::new(move |ask| Box::pin(async move { ask_program(ask, desktop().await).await }))
}

fn broken(why: impl ToString) -> Failure {
    Failure {
        code: "daemon.internal".into(),
        message: "murmur could not start its own program".into(),
        why: why.to_string(),
        fix: "run `murmur doctor` on that machine".into(),
    }
}

async fn ask_program(ask: LocalAsk, desktop: Desktop) -> Answer {
    let mut process = start_again(NAME).map_err(broken)?;
    process
        .envs(desktop.unwrap_or_default())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = tokio::process::Command::from(process)
        .kill_on_drop(true)
        .spawn()
        .map_err(broken)?;
    if let Some(mut stdin) = child.stdin.take() {
        let text = serde_json::to_vec(&ask).map_err(broken)?;
        stdin.write_all(&text).await.map_err(broken)?;
    }
    let output = child.wait_with_output().await.map_err(broken)?;
    read(&String::from_utf8_lossy(&output.stdout))
}

fn read(output: &str) -> Answer {
    let output = output.trim_end();
    let (text, last) = output.rsplit_once('\n').unwrap_or(("", output));
    let mut reply = serde_json::from_str::<Answer>(last).map_err(broken)??;
    reply.text = text.trim().to_owned();
    Ok(reply)
}

pub async fn run(matches: ArgMatches) -> Outcome {
    let then = matches.get_one::<String>("then").map(String::as_str);
    if let Some(then) = then {
        tokio::time::sleep(AFTER).await;
        if then == "rollback" {
            // Like an update that the daemon began: it hears how this ended.
            let asked = format!("--{}", spread::ASKED);
            let mut update = start_again("update").map_err(broken)?;
            update.args(["--rollback", &asked]);
            let ended = tokio::process::Command::from(update).status().await;
            return ended.map(|_| exit::OK).map_err(broken);
        }
        let then = match then {
            "enable" => Then::Enable,
            _ => Then::Restart,
        };
        return afar::carry_out(&mut Env::real(), then).map(|()| exit::OK);
    }
    let answer = match serde_json::from_reader(std::io::stdin()) {
        Ok(ask) => carry_out(ask).await,
        Err(error) => Err(broken(error)),
    };
    // On a line of its own, whatever came before.
    println!("\n{}", serde_json::to_string(&answer).map_err(broken)?);
    Ok(exit::OK)
}

async fn carry_out(ask: LocalAsk) -> Answer {
    let mut reply = LocalReply::default();
    match ask {
        LocalAsk::Look => {
            let settings = settings::Settings::read()?;
            reply.place = Some(LocalPlace {
                at_login: Some(afar::at_login(&mut Env::real())),
                ..hotkeys::for_afar(settings)
            });
        }
        LocalAsk::InStream { act } => {
            reply.pressed = tokio::task::block_in_place(|| clip::in_stream(act))?;
        }
        LocalAsk::Cursor { shows } => settings::set_cursor(&shows)?,
        LocalAsk::Terminal { program } => {
            settings::set_terminal(program.as_deref().unwrap_or_default())?;
        }
        LocalAsk::Screen { change } => settings::set_screen(change)?,
        LocalAsk::TryScreen => try_screen().await?,
        LocalAsk::InstallKeys {
            copy,
            add,
            paste,
            window,
        } => tokio::task::block_in_place(|| {
            let keys = hotkeys::chosen(|option| match option {
                "copy" => copy.clone(),
                "add" => add.clone(),
                "paste" => paste.clone(),
                _ => window.clone(),
            })?;
            println!("{}", hotkeys::preview(&Env::real().look(), &keys)?);
            hotkeys::apply(&keys)
        })?,
        LocalAsk::RemoveKeys => tokio::task::block_in_place(hotkeys::take_out)?,
        LocalAsk::AtLogin { enabled } => afar::set_at_login(&mut Env::real(), enabled)?,
        LocalAsk::TestKeys { seconds } => {
            if hotkeys::place() == Place::Nowhere {
                let why = "keys belong to a desktop, and nobody is logged in to one there";
                return Err(failure(&DesktopError::NoDisplay(why.into())));
            }
            hotkeys::test::run_for(seconds.into(), false).await?;
        }
        LocalAsk::Check => {
            let mut env = Env::real();
            equip(&mut env);
            reply.checks = afar::examine(&mut env).await;
        }
        LocalAsk::Repair => {
            let mut env = Env::real();
            equip(&mut env);
            let (checks, failed, then) = afar::repair(&mut env).await;
            for failure in failed {
                println!("{}: {}. {}.", failure.message, failure.why, failure.fix);
            }
            reply.checks = checks;
            if let Some(then) = then {
                begin(then)?;
                reply.begun = true;
            }
        }
        LocalAsk::Rollback => {
            update::can_roll_back()?;
            spread::apart(&[NAME, "rollback"]).map_err(broken)?;
            reply.begun = true;
        }
        LocalAsk::Restart => {
            if !afar::can_restart(&mut Env::real()) {
                return Err(Failure {
                    code: "control.by_hand".into(),
                    message: "this murmur was started by hand".into(),
                    why: "nothing would start it again after it ends".into(),
                    fix: "run `murmur service enable` on that machine".into(),
                });
            }
            begin(Then::Restart)?;
            reply.begun = true;
        }
    }
    Ok(reply)
}

/// Shows for a moment where the boxes and the files are.
pub(crate) async fn try_screen() -> Result<(), Failure> {
    is_possible(None).map_err(|error| failure(&error))?;
    if companion::windows::sample().await {
        println!("Look at the screen of that machine. The samples stay for a few seconds.");
        return Ok(());
    }
    Err(Failure {
        code: "desktop.not_running".into(),
        message: "the samples could not be shown".into(),
        why: "the part of murmur that shows notifications does not answer".into(),
        fix: "run `murmur service restart` on that machine, then try again".into(),
    })
}

fn begin(then: Then) -> Result<(), Failure> {
    let word = match then {
        Then::Restart => "restart",
        Then::Enable => "enable",
    };
    spread::apart(&[NAME, word]).map_err(broken)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_is_the_answer_and_the_others_are_for_people() {
        let answer: Answer = Ok(LocalReply {
            begun: true,
            ..LocalReply::default()
        });
        let line = serde_json::to_string(&answer).unwrap();
        let reply = read(&format!("✓ They work now.\nReally.\n\n{line}\n")).unwrap();
        assert!(reply.begun);
        assert_eq!(reply.text, "✓ They work now.\nReally.");
        assert_eq!(read(&line).unwrap().text, "");

        let bad: Answer = Err(broken("x"));
        let line = serde_json::to_string(&bad).unwrap();
        assert_eq!(read(&line).unwrap_err().code, "daemon.internal");
        for nothing in ["", "\n", "killed"] {
            assert_eq!(read(nothing).unwrap_err().code, "daemon.internal");
        }
    }
}
