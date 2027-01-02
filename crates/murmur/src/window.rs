//! `murmur ui`: the window, or the page in a browser.

use std::io::IsTerminal;

use clap::ArgMatches;
use murmur_cli::{Env, exit};

use crate::{Outcome, companion, failure, hotkeys, page};

pub async fn run(matches: ArgMatches) -> Outcome {
    let clicked = matches.get_flag("notify");
    if matches.get_flag("page") || !murmur_window::is_possible() {
        return page::open(&mut Env::real(), !clicked).await;
    }
    let is_held = matches.get_flag("held");
    // The companion keeps the login of its windows, so one from the menu opens there. One
    // from a terminal has the login of that.
    if !is_held && !std::io::stdin().is_terminal() {
        let mut wanted = vec!["ui"];
        wanted.extend(matches.get_flag("toggle").then_some("--toggle"));
        wanted.extend(clicked.then_some("--notify"));
        let at = matches.get_one::<String>("at");
        wanted.extend(at.into_iter().flat_map(|at| ["--at", at]));
        if companion::windows::ask(&wanted).await {
            return Ok(exit::OK);
        }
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
        stream: hotkeys::stream::about,
        copied,
        key: match is_held {
            true => companion::windows::held(),
            false => murmur_window::Key::default(),
        },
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

/// For the window, whose own toolkit knows no copied files.
fn copied() -> murmur_window::Copied {
    use murmur_desktop::clipboard::{Content, read};
    match read(None).map(|clip| clip.content) {
        Ok(Content::Files(files) | Content::Both { files, .. }) => {
            murmur_window::Copied::Files(files)
        }
        Ok(Content::Image(png)) => murmur_window::Copied::Picture(png),
        Ok(Content::Text(_)) | Err(_) => murmur_window::Copied::Nothing,
    }
}
