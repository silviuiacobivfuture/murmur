//! `murmur ui` where there is no native window: opens the same thing as a page
//! in the browser.

use std::{
    ffi::OsStr,
    io::Write,
    process::{Command, Stdio},
    time::Duration,
};

use murmur_cli::{Env, exit};
use murmur_core::Label;
use murmur_proto::{Failure, Reply, Request, Status};
use tempfile::NamedTempFile;

use crate::Outcome;

const LOOK_AGAIN: Duration = Duration::from_millis(500);
/// For the page to start, here or on the main machine.
const STARTS_WITHIN: Duration = Duration::from_secs(10);
/// For the Human to confirm it. The code works for five minutes.
const PATIENCE: Duration = Duration::from_secs(2 * 60);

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
    if status.web.is_none() && status.roles.page_url.is_none() {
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
        let start = tokio::time::Instant::now();
        status = murmur_cli::status(env).await?;
        while status.web.is_none()
            && status.roles.page_url.is_none()
            && start.elapsed() < STARTS_WITHIN
        {
            tokio::time::sleep(LOOK_AGAIN).await;
            status = murmur_cli::status(env).await?;
        }
    }
    if let Some((url, machine)) = elsewhere(&status) {
        env.note(&format!(
            "Your main machine serves the page, and that is {machine} now. If this browser is \
             not paired there yet, run `murmur web pair` on {machine}."
        ));
        show(OsStr::new(&url)).map_err(|error| not_opened(&error))?;
        return Ok(exit::OK);
    }
    if let Some(known) = address(&status, &browser) {
        show(OsStr::new(&known)).map_err(|error| not_opened(&error))?;
        return Ok(exit::OK);
    }
    let Reply::PairCode { url, .. } = murmur_cli::ask(env, &Request::PairPhone).await? else {
        return Err(unexpected());
    };
    // Noticed from here on, so that the file never stays behind.
    let mut stopped = std::pin::pin!(tokio::signal::ctrl_c());
    tokio::select! {
        biased;
        _ = &mut stopped => return Ok(exit::OK),
        () = std::future::ready(()) => {}
    }
    let page = redirect(&format!("{url}&name={browser}")).map_err(|error| not_opened(&error))?;
    show(page.path().as_os_str()).map_err(|error| not_opened(&error))?;
    env.note("Confirm in the browser that it may show and control murmur.");
    // The file is deleted when this ends.
    let paired = async {
        while !is_paired(env, &browser).await {
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    };
    tokio::select! {
        () = paired => env.note("This browser is paired. `murmur ui` opens it at once from now on."),
        () = tokio::time::sleep(PATIENCE) => env.note("It is not paired yet. Run `murmur ui` again to try once more."),
        _ = &mut stopped => {}
    }
    Ok(exit::OK)
}

async fn is_paired(env: &Env, browser: &Label) -> bool {
    let status = murmur_cli::status(env).await;
    status.is_ok_and(|status| status.phones.contains(browser))
}

/// A page that leads to the pairing link. Other accounts on this computer can
/// read the arguments of a program, but not this file.
fn redirect(link: &str) -> std::io::Result<NamedTempFile> {
    let folder = std::env::home_dir().unwrap_or_else(std::env::temp_dir);
    // Browsers in a sandbox cannot read hidden folders or the one for temporary
    // files.
    let mut file = tempfile::Builder::new()
        .prefix("murmur-pairing-")
        .suffix(".html")
        .tempfile_in(folder)?;
    let link = link
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;");
    write!(
        file,
        "<!DOCTYPE html><meta charset=\"utf-8\"><title>murmur</title>\
         <meta http-equiv=\"refresh\" content=\"0;url={link}\">"
    )?;
    file.flush()?;
    Ok(file)
}

fn not_opened(error: &std::io::Error) -> Failure {
    Failure {
        code: "ui.browser".into(),
        message: "the browser could not be opened".into(),
        why: error.to_string(),
        fix: "run `murmur web pair` and open the link it shows".into(),
    }
}

fn unexpected() -> Failure {
    Failure {
        code: "ui.reply".into(),
        message: "the murmur daemon gave an unexpected answer".into(),
        why: "it is probably another version than this program".into(),
        fix: "run `murmur service restart`".into(),
    }
}

/// Where the page is, and on which machine, if another one serves it.
fn elsewhere(status: &Status) -> Option<(String, Label)> {
    let url = status.roles.page_url.clone();
    let main = status.roles.main.clone()?;
    let machine = main.standing_in.unwrap_or(main.machine);
    url.filter(|_| status.web.is_none()).zip(Some(machine))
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

fn show(link: &OsStr) -> std::io::Result<()> {
    // For tests, and for whoever prefers another browser.
    let chosen = std::env::var_os("MURMUR_BROWSER").filter(|chosen| !chosen.is_empty());
    let mut command = match &chosen {
        Some(chosen) => Command::new(chosen),
        None => opener(),
    };
    let done = command
        .arg(link)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    match done.success() {
        true => Ok(()),
        false => Err(std::io::Error::other(format!("it ended with {done}"))),
    }
}

/// Opens an address with the Human's own browser. None of them uses a shell.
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

    #[test]
    fn the_page_of_another_machine_is_opened_there() {
        let url = "http://100.64.0.2:47801/";
        let mut status = Status::default();
        assert_eq!(elsewhere(&status), None);
        status.roles.page_url = Some(url.into());
        status.roles.main = Some(murmur_proto::Holder {
            machine: "desk".parse().unwrap(),
            is_chosen: true,
            state: murmur_proto::Holding::Here,
            standing_in: None,
        });
        let on = |name: &str| Some((url.to_owned(), name.parse().unwrap()));
        assert_eq!(elsewhere(&status), on("desk"));
        if let Some(main) = &mut status.roles.main {
            main.standing_in = Some("laptop".parse().unwrap());
        }
        assert_eq!(elsewhere(&status), on("laptop"));
        status.web = status.roles.page_url.clone();
        assert_eq!(elsewhere(&status), None, "it is this one");
    }
}
