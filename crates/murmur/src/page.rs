//! `murmur ui` where there is no native window: opens the same thing as a page
//! in the browser.

use std::{ffi::OsStr, time::Duration};

use murmur_cli::{Env, exit};
use murmur_client::browser;
use murmur_proto::{Failure, Request, Status};

use crate::Outcome;

const LOOK_AGAIN: Duration = Duration::from_millis(500);
/// For the page to start, here or on another machine.
const STARTS_WITHIN: Duration = Duration::from_secs(20);

/// `asked` is false for a click on a notification, which must not make this
/// machine reachable by itself.
pub async fn open(env: &mut Env, asked: bool) -> Outcome {
    let mut status = murmur_cli::status(env).await?;
    if !status.machines.iter().any(|machine| machine.is_this) {
        return Err(Failure {
            code: "ui.no_room".into(),
            message: "there is nothing to show yet".into(),
            why: "this machine is in no murmur room".into(),
            fix: "run `murmur setup` in a terminal".into(),
        });
    }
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
             each must sign in with the password of murmur. `murmur web disable` turns it off.",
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
    let Some(url) = address(&status) else {
        let page = status.roles.page.as_ref();
        let why = page.and_then(|page| page.nobody());
        return Err(Failure {
            code: "ui.page_starts".into(),
            message: "the page does not answer yet".into(),
            why: why
                .unwrap_or("no machine serves it at the moment")
                .trim_end_matches('.')
                .into(),
            fix: "run `murmur web` to see why, then run `murmur ui` again".into(),
        });
    };
    browser::open(OsStr::new(&url)).map_err(|error| not_opened(&error))?;
    env.note(&format!(
        "Opened {url} in your browser. If it asks, sign in there with the password of murmur."
    ));
    Ok(exit::OK)
}

/// Where the page is, here or on another machine.
fn address(status: &Status) -> Option<String> {
    let other = || status.roles.page_url.clone();
    status.web.clone().or_else(other)
}

fn not_opened(error: &std::io::Error) -> Failure {
    Failure {
        code: "ui.browser".into(),
        message: "the browser could not be opened".into(),
        why: error.to_string(),
        fix: "run `murmur web` and open the address that it shows".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_is_opened_where_it_is() {
        let mut status = Status::default();
        assert_eq!(address(&status), None);
        let there = Some("http://100.64.0.2:47801/".to_owned());
        status.roles.page_url.clone_from(&there);
        assert_eq!(address(&status), there);
        let here = Some("http://100.64.0.1:47801/".to_owned());
        status.web.clone_from(&here);
        assert_eq!(address(&status), here);
    }
}
