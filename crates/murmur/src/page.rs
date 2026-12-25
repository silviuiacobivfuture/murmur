//! `murmur ui` where there is no native window: opens the same thing as a page
//! in the browser.

use std::{
    ffi::OsStr,
    process::{Command, Stdio},
};

use murmur_cli::{Env, exit};
use murmur_core::Label;
use murmur_proto::{Failure, Reply, Request, Status};

use crate::Outcome;

/// `asked` is false for a click on a notification, which must not make this
/// machine reachable by itself.
pub async fn open(env: &mut Env, asked: bool) -> Outcome {
    let mut status = murmur_cli::status(env).await?;
    let Some(own) = status.machines.iter().find(|machine| machine.is_this) else {
        return Err(Failure {
            code: "ui.no_session".into(),
            message: "there is nothing to show yet".into(),
            why: "this machine is in no murmur session".into(),
            fix: "run `murmur setup` in a terminal".into(),
        });
    };
    let browser = browser_name(&own.name);
    if status.web.is_none() {
        if !asked {
            return Err(Failure {
                code: "ui.page_off".into(),
                message: "murmur's page is off".into(),
                why: "on this system murmur is a page in your browser".into(),
                fix: "run `murmur ui` in a terminal once, which turns it on".into(),
            });
        }
        murmur_cli::ask(env, &Request::SetWeb { enabled: true }).await?;
        env.note(
            "Turned on murmur's page. Your other devices on the tailnet can reach it too, but \
             each must be paired first. `murmur web disable` turns it off.",
        );
        status = murmur_cli::status(env).await?;
    }
    let link = match address(&status, &browser) {
        Some(known) => known,
        None => match murmur_cli::ask(env, &Request::PairPhone).await? {
            Reply::PairCode { url, .. } => {
                env.note("Confirm in the browser that it may show and control murmur.");
                format!("{url}&name={browser}")
            }
            _ => return Err(unexpected()),
        },
    };
    show(&link).map_err(|error| Failure {
        code: "ui.browser".into(),
        message: "the browser could not be opened".into(),
        why: error.to_string(),
        fix: "run `murmur web pair` and open the link it shows".into(),
    })?;
    Ok(exit::OK)
}

fn unexpected() -> Failure {
    Failure {
        code: "ui.reply".into(),
        message: "the murmur daemon gave an unexpected answer".into(),
        why: "it is probably another version than this program".into(),
        fix: "run `murmur service restart`".into(),
    }
}

/// The page's address if this machine's browser is paired already.
fn address(status: &Status, browser: &Label) -> Option<String> {
    status
        .phones
        .contains(browser)
        .then(|| status.web.clone())?
}

/// The same each time, so that one browser is paired once.
fn browser_name(machine: &Label) -> Label {
    const END: &str = "-browser";
    let start: String = machine.as_str().chars().take(63 - END.len()).collect();
    let name = format!("{}{END}", start.trim_end_matches('-'));
    name.parse().unwrap_or_else(|_| machine.clone())
}

fn show(link: &str) -> std::io::Result<()> {
    // For tests, and for whoever prefers another browser.
    let chosen = std::env::var_os("MURMUR_BROWSER").filter(|chosen| !chosen.is_empty());
    let mut command = match &chosen {
        Some(chosen) => Command::new(chosen),
        None => opener(),
    };
    let done = command
        .arg(OsStr::new(link))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    match done.success() {
        true => Ok(()),
        false => Err(std::io::Error::other(format!("it ended with {done}"))),
    }
}

/// Opens an address with the user's own browser. None of them uses a shell.
fn opener() -> Command {
    if cfg!(target_os = "macos") {
        Command::new("/usr/bin/open")
    } else if cfg!(windows) {
        let mut command = Command::new("rundll32.exe");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_paired_once() {
        let machine: Label = "desk".parse().unwrap();
        let browser = browser_name(&machine);
        assert_eq!(browser.as_str(), "desk-browser");
        let long: Label = "a".repeat(63).parse().unwrap();
        assert_eq!(browser_name(&long).as_str().len(), 63);

        let mut status = Status {
            web: Some("http://desk.example.ts.net:47801/".into()),
            ..Status::default()
        };
        assert_eq!(address(&status, &browser), None);
        status.phones.push(browser.clone());
        assert_eq!(address(&status, &browser), status.web);
    }
}
